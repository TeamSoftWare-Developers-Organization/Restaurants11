use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockAcquireOutcome {
    Acquired,
    AlreadyLocked,
    BackendUnavailable,
}

/// واجهة القفل الموزع السريع (Redis `SET key token NX PX ttl_ms` + سكربت Lua للإطلاق الشرطي).
/// يبقى PostgreSQL (`UPDATE ... WHERE status='READY' AND driver_id IS NULL`) دائماً خط الحسم الإلزامي.
pub trait DistributedLock: Send + Sync {
    fn acquire<'a>(
        &'a self,
        key: &'a str,
        token: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, LockAcquireOutcome>;

    fn release<'a>(&'a self, key: &'a str, token: &'a str) -> BoxFuture<'a, ()>;
}

/// تطبيق احتياطي محلي عند غياب `REDIS_URL` — يعيد `BackendUnavailable`
/// فتتولى PostgreSQL حسم القفل ذرياً دون تجاوزه.
#[derive(Default)]
pub struct NoopDistributedLock;

impl DistributedLock for NoopDistributedLock {
    fn acquire<'a>(
        &'a self,
        _key: &'a str,
        _token: &'a str,
        _ttl: Duration,
    ) -> BoxFuture<'a, LockAcquireOutcome> {
        Box::pin(async { LockAcquireOutcome::BackendUnavailable })
    }

    fn release<'a>(&'a self, _key: &'a str, _token: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// سكربت Lua القياسي للإطلاق الشرطي (يحذف المفتاح فقط إذا طابقت القيمة `token`).
pub const REDIS_UNLOCK_LUA: &str = r#"
if redis.call("GET", KEYS[1]) == ARGV[1] then
    return redis.call("DEL", KEYS[1])
else
    return 0
end
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tokio::sync::Barrier;

    #[derive(Default)]
    struct MockRedisLock {
        map: Mutex<HashMap<String, String>>,
    }

    impl DistributedLock for MockRedisLock {
        fn acquire<'a>(
            &'a self,
            key: &'a str,
            token: &'a str,
            _ttl: Duration,
        ) -> BoxFuture<'a, LockAcquireOutcome> {
            let k = key.to_string();
            let t = token.to_string();
            Box::pin(async move {
                let mut g = self.map.lock().unwrap();
                if g.contains_key(&k) {
                    LockAcquireOutcome::AlreadyLocked
                } else {
                    g.insert(k, t);
                    LockAcquireOutcome::Acquired
                }
            })
        }

        fn release<'a>(&'a self, key: &'a str, token: &'a str) -> BoxFuture<'a, ()> {
            let k = key.to_string();
            let t = token.to_string();
            Box::pin(async move {
                let mut g = self.map.lock().unwrap();
                if g.get(&k).map(String::as_str) == Some(t.as_str()) {
                    g.remove(&k);
                }
            })
        }
    }

    #[tokio::test]
    async fn five_concurrent_drivers_only_one_acquires_lock() {
        let lock = Arc::new(MockRedisLock::default());
        let barrier = Arc::new(Barrier::new(5));
        let mut handles = Vec::new();

        for i in 0..5 {
            let l = lock.clone();
            let b = barrier.clone();
            handles.push(tokio::spawn(async move {
                b.wait().await;
                l.acquire(
                    "lock:delivery:order:tenant-1:order-1",
                    &format!("drv-{i}"),
                    Duration::from_secs(10),
                )
                .await
            }));
        }

        let mut acquired = 0;
        let mut already_locked = 0;
        for h in handles {
            match h.await.unwrap() {
                LockAcquireOutcome::Acquired => acquired += 1,
                LockAcquireOutcome::AlreadyLocked => already_locked += 1,
                LockAcquireOutcome::BackendUnavailable => {}
            }
        }
        assert_eq!(acquired, 1);
        assert_eq!(already_locked, 4);
    }
}
