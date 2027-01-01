"""
عميل OpenBao Transit & Dynamic Database Credentials لنظام RestoERP.

- يقرأ الإعدادات من متغيرات البيئة في الذاكرة فقط (BAO_ADDR / BAO_ROLE_ID / BAO_SECRET_ID أو BAO_TOKEN)
  ولا يقرأ أي ملف .env نصي في الإنتاج.
- صيغة التوقيع المتوافقة 100% مع core/license_service.py (_verify_ed25519_license_token):
  التحقق يتم مباشرةً على بايتات الحمولة القياسية الخام (canonical JSON UTF-8 bytes) — وليس على بصمة SHA-256.
  لذلك نُرسل base64(payload_bytes) إلى transit/sign/<key> ونُرجع:
  RS2.<base64url_nopad(payload_bytes)>.<base64url_nopad(raw_ed25519_signature)>
"""

from __future__ import annotations

import base64
from dataclasses import dataclass
import json
import os
import threading
import time
from typing import Any, Optional
import urllib.error
import urllib.request


class OpenBaoError(RuntimeError):
    """استثناء موحد لأخطاء الاتصال أو المصادقة أو الاستجابات غير الصالحة من OpenBao."""


def _b64url_nopad(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def canonicalize_payload(payload: dict[str, Any] | bytes | str) -> bytes:
    """تحويل حمولة الترخيص إلى بايتات JSON قياسية ثابتة الترتيب والمسافات."""
    if isinstance(payload, bytes):
        return payload
    if isinstance(payload, str):
        return payload.encode("utf-8")
    return json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


@dataclass
class _CachedLease:
    value: Any
    expires_at: float  # monotonic timestamp

    def is_valid(self, buffer_seconds: float = 30.0) -> bool:
        return time.monotonic() + buffer_seconds < self.expires_at


class OpenBaoClient:
    """عميل خفيف وآمن للتعامل مع OpenBao Transit Ed25519 وأسرار PostgreSQL الديناميكية."""

    def __init__(
        self,
        addr: Optional[str] = None,
        role_id: Optional[str] = None,
        secret_id: Optional[str] = None,
        token: Optional[str] = None,
        transit_key: Optional[str] = None,
        db_role: Optional[str] = None,
        timeout: float = 8.0,
    ) -> None:
        self.addr = (addr or os.environ.get("BAO_ADDR") or "").rstrip("/")
        if not self.addr:
            raise OpenBaoError("متغير البيئة BAO_ADDR غير مضبوط.")

        self.role_id = (role_id or os.environ.get("BAO_ROLE_ID") or "").strip()
        self.secret_id = (secret_id or os.environ.get("BAO_SECRET_ID") or "").strip()
        self._static_token = (token or os.environ.get("BAO_TOKEN") or "").strip()
        self.transit_key = (transit_key or os.environ.get("BAO_TRANSIT_KEY") or "restoerp-license").strip()
        self.db_role = (db_role or os.environ.get("BAO_DB_ROLE") or "resto-runtime").strip()
        self.timeout = timeout

        self._lock = threading.Lock()
        self._cached_token: Optional[_CachedLease] = None
        self._cached_db_creds: Optional[_CachedLease] = None

    def _http_json(
        self,
        method: str,
        path: str,
        body: Optional[dict[str, Any]] = None,
        auth_token: Optional[str] = None,
    ) -> dict[str, Any]:
        url = f"{self.addr}{path}"
        headers = {"Accept": "application/json"}
        data: Optional[bytes] = None
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = "application/json"
        if auth_token:
            headers["X-Vault-Token"] = auth_token

        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                raw = resp.read().decode("utf-8")
                parsed = json.loads(raw) if raw else {}
                if not isinstance(parsed, dict):
                    raise OpenBaoError(f"استجابة غير صالحة من OpenBao ({path}).")
                return parsed
        except urllib.error.HTTPError as exc:
            detail = ""
            try:
                detail = exc.read().decode("utf-8", errors="replace")
            except Exception:
                pass
            if exc.code in (401, 403):
                with self._lock:
                    self._cached_token = None
                raise OpenBaoError(f"رفض OpenBao المصادقة أو الصلاحية (HTTP {exc.code}): {detail}") from exc
            raise OpenBaoError(f"خطأ OpenBao (HTTP {exc.code}) على {path}: {detail}") from exc
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
            raise OpenBaoError(f"تعذر الاتصال أو تحليل استجابة OpenBao على {path}: {exc}") from exc

    def _get_token(self) -> str:
        with self._lock:
            if self._cached_token and self._cached_token.is_valid(buffer_seconds=30.0):
                return str(self._cached_token.value)

        if self.role_id and self.secret_id:
            resp = self._http_json(
                "POST",
                "/v1/auth/approle/login",
                body={"role_id": self.role_id, "secret_id": self.secret_id},
            )
            auth = resp.get("auth") or {}
            client_token = str(auth.get("client_token") or "").strip()
            lease_duration = float(auth.get("lease_duration") or 0)
            if not client_token:
                raise OpenBaoError("استجابة AppRole لا تحتوي على client_token.")
            ttl = lease_duration if lease_duration > 0 else 300.0
            with self._lock:
                self._cached_token = _CachedLease(value=client_token, expires_at=time.monotonic() + ttl)
            return client_token

        if self._static_token:
            return self._static_token

        raise OpenBaoError("لم تُضبط بيانات مصادقة OpenBao (BAO_ROLE_ID/BAO_SECRET_ID أو BAO_TOKEN).")

    def fetch_public_key_b64(self) -> str:
        """قراءة المفتاح العام Ed25519 (Base64) لآخر إصدار من مفتاح Transit."""
        token = self._get_token()
        resp = self._http_json("GET", f"/v1/transit/keys/{self.transit_key}", auth_token=token)
        keys = (resp.get("data") or {}).get("keys") or {}
        if not isinstance(keys, dict) or not keys:
            raise OpenBaoError(f"استجابة المفتاح العام فارغة للمفتاح '{self.transit_key}'.")

        latest_version = max(keys.keys(), key=lambda k: int(k) if str(k).isdigit() else -1)
        pub_key = str((keys.get(latest_version) or {}).get("public_key") or "").strip()
        if not pub_key:
            raise OpenBaoError(f"المفتاح العام مفقود للإصدار {latest_version}.")
        return pub_key

    def sign_license_payload(self, canonical_payload: dict[str, Any] | bytes | str) -> str:
        """
        توقيع حمولة الترخيص القياسية مباشرةً عبر OpenBao Transit Ed25519
        وإرجاع رمز متوافق مع verify_product_key() بصيغة: RS2.<payload_b64url>.<sig_b64url>
        """
        payload_bytes = canonicalize_payload(canonical_payload)
        token = self._get_token()
        resp = self._http_json(
            "POST",
            f"/v1/transit/sign/{self.transit_key}",
            body={"input": base64.b64encode(payload_bytes).decode("ascii")},
            auth_token=token,
        )
        vault_sig = str((resp.get("data") or {}).get("signature") or "").strip()
        if not vault_sig.startswith("vault:v") or ":" not in vault_sig:
            raise OpenBaoError("استجابة التوقيع من OpenBao غير مكتملة أو بصيغة غير متوقعة.")

        sig_b64 = vault_sig.rsplit(":", 1)[-1].strip()
        if not sig_b64:
            raise OpenBaoError("قيمة التوقيع مفقودة في استجابة OpenBao.")

        try:
            sig_bytes = base64.b64decode(sig_b64)
        except Exception as exc:
            raise OpenBaoError(f"تعذر فك ترميز التوقيع Base64: {exc}") from exc

        if len(sig_bytes) != 64:
            raise OpenBaoError(f"طول توقيع Ed25519 غير صالح ({len(sig_bytes)} بايت بدلاً من 64).")

        return f"RS2.{_b64url_nopad(payload_bytes)}.{_b64url_nopad(sig_bytes)}"

    def fetch_db_credentials(self, min_ttl_seconds: float = 60.0) -> dict[str, Any]:
        """
        جلب اعتمادات PostgreSQL الديناميكية قصيرة العمر مع إعادة استخدام الـ lease
        في الذاكرة طالما يتبقى أكثر من min_ttl_seconds.
        """
        with self._lock:
            if self._cached_db_creds and self._cached_db_creds.is_valid(buffer_seconds=min_ttl_seconds):
                return dict(self._cached_db_creds.value)

        token = self._get_token()
        resp = self._http_json("GET", f"/v1/database/creds/{self.db_role}", auth_token=token)
        data = resp.get("data") or {}
        username = str(data.get("username") or "").strip()
        password = str(data.get("password") or "").strip()
        lease_duration = float(resp.get("lease_duration") or 0)
        lease_id = str(resp.get("lease_id") or "").strip()
        if not username or not password:
            raise OpenBaoError("استجابة اعتمادات قاعدة البيانات من OpenBao ناقصة.")

        creds = {
            "username": username,
            "password": password,
            "lease_id": lease_id,
            "lease_duration": lease_duration,
        }
        if lease_duration > min_ttl_seconds:
            with self._lock:
                self._cached_db_creds = _CachedLease(value=creds, expires_at=time.monotonic() + lease_duration)
        return dict(creds)
