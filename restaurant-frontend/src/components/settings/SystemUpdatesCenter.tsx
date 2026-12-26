'use client';

import React, { useState, useEffect, useCallback } from 'react';
import {
    RefreshCw,
    Download,
    CheckCircle2,
    AlertCircle,
    WifiOff,
    Database,
    Monitor,
    Globe,
    Sparkles,
    Clock,
    ExternalLink,
    ShieldCheck,
    Layers,
    GitBranch,
    Wifi,
    Rocket,
    FolderOpen,
    Loader2,
} from 'lucide-react';
import {
    settingsService,
    SystemUpdateInfo,
    ApplyMigrationsResult,
    UpdateDownloadStatus,
} from '@/services/settingsService';
import { isDesktopRuntime } from '@/lib/runtime';
import { copyTextToClipboard } from '@/lib/clipboard';

const DEFAULT_GITHUB_REPO = 'TeamSoftWare-Developers-Organization/Restaurants11';

function compareSemver(a: string, b: string): number {
    const parse = (v: string) =>
        (v.match(/\d+/g) || ['0', '0', '0'])
            .slice(0, 3)
            .map((n) => parseInt(n, 10));
    const pa = parse(a);
    const pb = parse(b);
    for (let i = 0; i < 3; i++) {
        const diff = (pa[i] || 0) - (pb[i] || 0);
        if (diff !== 0) return diff;
    }
    return 0;
}

async function enrichFromDirectGitHub(base: SystemUpdateInfo): Promise<SystemUpdateInfo> {
    const repo = base.github_repo || DEFAULT_GITHUB_REPO;
    const headers = { Accept: 'application/vnd.github+json' };

    try {
        const relRes = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, { headers });
        if (relRes.ok) {
            const rel = await relRes.json();
            const tag = String(rel.tag_name || base.current_version).replace(/^v/i, '');
            let downloadUrl = String(rel.html_url || base.download_url);
            if (Array.isArray(rel.assets)) {
                const exeAsset = rel.assets.find(
                    (a: any) => String(a?.name || '').toLowerCase().endsWith('.exe') && a?.browser_download_url
                );
                if (exeAsset) downloadUrl = String(exeAsset.browser_download_url);
            }
            const hasNew = compareSemver(tag, base.current_version) > 0;
            return {
                ...base,
                github_connected: true,
                latest_version: tag,
                update_available: hasNew,
                status: hasNew ? 'update_available' : 'up_to_date',
                release_name: String(rel.name || `RestoSystem v${tag}`),
                release_notes: String(rel.body || base.release_notes),
                published_at: rel.published_at || base.published_at,
                download_url: downloadUrl,
                error_detail: null,
                message: hasNew
                    ? `تم الاتصال بـ GitHub: يتوفر إصدار جديد (v${tag}) جاهز للتحميل والتثبيت.`
                    : `متصل بخادم GitHub بنجاح. النظام محدّث بالكامل على الإصدار الأخير (v${base.current_version}).`,
            };
        }

        if (relRes.status === 404) {
            const commitRes = await fetch(`https://api.github.com/repos/${repo}/commits/main`, { headers });
            if (commitRes.ok) {
                const commitData = await commitRes.json();
                const sha = String(commitData.sha || '').slice(0, 7);
                const msg = String(commitData.commit?.message || '').split('\n')[0];
                return {
                    ...base,
                    github_connected: true,
                    status: 'up_to_date',
                    latest_commit_sha: sha || base.latest_commit_sha,
                    latest_commit_message: msg || base.latest_commit_message,
                    published_at: commitData.commit?.committer?.date || base.published_at,
                    release_notes: msg ? `آخر تحديث على GitHub (${sha}): ${msg}` : base.release_notes,
                    error_detail: null,
                    message: `متصل بخادم GitHub بنجاح. النظام يعمل على الإصدار الحالي (v${base.current_version}).`,
                };
            }
        }
    } catch {
        // الإبقاء على نتيجة الخادم إذا كان الجهاز فعلاً بدون إنترنت
    }
    return base;
}

function formatBytes(bytes: number): string {
    if (!bytes || bytes <= 0) return '0 MB';
    const mb = bytes / (1024 * 1024);
    return `${mb.toFixed(1)} MB`;
}

export default function SystemUpdatesCenter() {
    const [updateInfo, setUpdateInfo] = useState<SystemUpdateInfo | null>(null);
    const [checking, setChecking] = useState<boolean>(true);
    const [checkError, setCheckError] = useState<string | null>(null);

    const [downloadState, setDownloadState] = useState<UpdateDownloadStatus | null>(null);
    const [launchingInstaller, setLaunchingInstaller] = useState<boolean>(false);
    const [actionNotice, setActionNotice] = useState<{ type: 'success' | 'error' | 'info'; text: string } | null>(null);

    const [migrating, setMigrating] = useState<boolean>(false);
    const [migrationResult, setMigrationResult] = useState<ApplyMigrationsResult | null>(null);
    const [migrationError, setMigrationError] = useState<string | null>(null);
    const [isDesktop, setIsDesktop] = useState<boolean>(false);

    useEffect(() => {
        setIsDesktop(isDesktopRuntime());
    }, []);

    const desktopMode = isDesktop || updateInfo?.environment === 'desktop';

    const handleOpenExternalUrl = useCallback(async (url?: string | null) => {
        const target = (url || '').trim();
        if (!target) return;
        setActionNotice(null);

        if (!desktopMode) {
            window.open(target, '_blank', 'noopener,noreferrer');
            return;
        }

        // 1. المحاولة عبر أمر Tauri الأصلي (rundll32 / xdg-open)
        try {
            if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
                const { invoke } = await import('@tauri-apps/api/core');
                await invoke('open_external_url', { url: target });
                setActionNotice({ type: 'info', text: 'تم فتح الرابط في المتصفح الافتراضي.' });
                return;
            }
        } catch {
            // ننتقل للمحاولة عبر الخادم المحلي
        }

        // 2. المحاولة عبر الخادم المحلي Django (os.startfile على Windows)
        try {
            const res = await settingsService.openExternalUrl(target);
            setActionNotice({ type: 'info', text: res.message || 'تم فتح الرابط في المتصفح الافتراضي.' });
            return;
        } catch {
            // ننتقل لنسخ الرابط كحل احتياطي مضمون
        }

        const copied = await copyTextToClipboard(target);
        window.open(target, '_blank', 'noopener,noreferrer');
        setActionNotice({
            type: copied ? 'info' : 'error',
            text: copied
                ? 'تم نسخ رابط التحديث إلى الحافظة — الصقه في المتصفح لبدء التحميل.'
                : `تعذر فتح المتصفح تلقائياً. افتح الرابط يدوياً: ${target}`,
        });
    }, [desktopMode]);

    // استرجاع حالة أي تحميل جارٍ أو مكتمل عند فتح مركز التحديثات
    useEffect(() => {
        let cancelled = false;
        const loadDownloadState = async () => {
            try {
                const st = await settingsService.getUpdateDownloadStatus();
                if (!cancelled && st && st.status !== 'idle') {
                    setDownloadState(st);
                }
            } catch {
                // تجاهل في حال عدم توفر النقطة على خادم قديم
            }
        };
        void loadDownloadState();
        return () => {
            cancelled = true;
        };
    }, []);

    // متابعة تقدم التحميل لحظياً أثناء التحميل
    useEffect(() => {
        if (downloadState?.status !== 'downloading') return;
        const timer = window.setInterval(async () => {
            try {
                const st = await settingsService.getUpdateDownloadStatus();
                setDownloadState(st);
            } catch {
                // الإبقاء على آخر حالة
            }
        }, 700);
        return () => window.clearInterval(timer);
    }, [downloadState?.status]);

    const handleDownloadUpdate = useCallback(async () => {
        if (!updateInfo?.download_url) return;
        setActionNotice(null);

        const isExeUrl = updateInfo.download_url.toLowerCase().endsWith('.exe');
        if (!desktopMode || !isExeUrl) {
            await handleOpenExternalUrl(updateInfo.download_url);
            return;
        }

        try {
            const st = await settingsService.startUpdateDownload(
                updateInfo.download_url,
                updateInfo.latest_version
            );
            setDownloadState(st);
        } catch (err: any) {
            const status = err?.response?.status;
            // إذا كان الخادم المحلي أقدم أو رفض الطلب نفتح رابط التحميل مباشرة في المتصفح
            if (status === 404 || status === 405) {
                await handleOpenExternalUrl(updateInfo.download_url);
                return;
            }
            setActionNotice({
                type: 'error',
                text:
                    err?.response?.data?.message ||
                    err?.message ||
                    'تعذر بدء التحميل داخل التطبيق. جاري محاولة الفتح في المتصفح...',
            });
            await handleOpenExternalUrl(updateInfo.download_url);
        }
    }, [desktopMode, handleOpenExternalUrl, updateInfo]);

    const handleLaunchInstaller = useCallback(async () => {
        setLaunchingInstaller(true);
        setActionNotice(null);
        try {
            const res = await settingsService.launchUpdateInstaller(downloadState?.file_path);
            setActionNotice({
                type: 'success',
                text: res.message || 'تم تشغيل مثبّت التحديث بنجاح! أكمل الخطوات في نافذة التثبيت.',
            });
        } catch (err: any) {
            setActionNotice({
                type: 'error',
                text:
                    err?.response?.data?.message ||
                    err?.message ||
                    'تعذر تشغيل المثبّت تلقائياً. يمكنك تشغيله يدوياً من مجلد التنزيلات (Downloads).',
            });
        } finally {
            setLaunchingInstaller(false);
        }
    }, [downloadState?.file_path]);

    const handleCheckUpdates = useCallback(async () => {
        setChecking(true);
        setCheckError(null);
        try {
            let data = await settingsService.checkSystemUpdates();
            // في حال تعذر اتصال الخادم المحلي بـ GitHub، نجرب الاتصال المباشر من واجهة التطبيق (WebView / Browser)
            if (!data.github_connected) {
                data = await enrichFromDirectGitHub(data);
            }
            setUpdateInfo(data);
        } catch (err: any) {
            setCheckError(
                err?.response?.data?.message ||
                err?.message ||
                'تعذر فحص التحديثات حالياً. تأكد من تشغيل الخادم الداخلي وحاول مجدداً.'
            );
        } finally {
            setChecking(false);
        }
    }, []);

    useEffect(() => {
        void handleCheckUpdates();
    }, [handleCheckUpdates]);

    const handleApplyMigrations = async () => {
        setMigrating(true);
        setMigrationError(null);
        setMigrationResult(null);
        try {
            const res = await settingsService.applyDatabaseMigrations();
            setMigrationResult(res);
        } catch (err: any) {
            setMigrationError(
                err?.response?.data?.message ||
                err?.message ||
                'حدث خطأ أثناء فحص وتحديث جداول قاعدة البيانات.'
            );
        } finally {
            setMigrating(false);
        }
    };

    const formatCheckedTime = (iso?: string | null) => {
        if (!iso) return 'الآن';
        try {
            return new Date(iso).toLocaleString('ar-LY', {
                year: 'numeric',
                month: 'short',
                day: 'numeric',
                hour: '2-digit',
                minute: '2-digit',
            });
        } catch {
            return iso;
        }
    };

    const statusConfig = (() => {
        if (!updateInfo) {
            return {
                badge: 'جاري الاتصال بـ GitHub...',
                icon: RefreshCw,
                cardTone: 'border-indigo-200 dark:border-indigo-900/40 bg-indigo-50/40 dark:bg-indigo-950/20',
                badgeTone: 'bg-indigo-100 dark:bg-indigo-900/50 text-indigo-700 dark:text-indigo-300',
                iconTone: 'bg-indigo-600 text-white',
            };
        }
        if (updateInfo.status === 'update_available') {
            return {
                badge: `إصدار جديد متاح v${updateInfo.latest_version}`,
                icon: Download,
                cardTone: 'border-amber-300 dark:border-amber-800/60 bg-amber-50/50 dark:bg-amber-950/20',
                badgeTone: 'bg-amber-100 dark:bg-amber-900/50 text-amber-800 dark:text-amber-300',
                iconTone: 'bg-amber-500 text-slate-950',
            };
        }
        if (updateInfo.status === 'offline') {
            return {
                badge: 'الوضع المحلي (غير متصل بـ GitHub)',
                icon: WifiOff,
                cardTone: 'border-slate-200 dark:border-slate-700 bg-slate-50/70 dark:bg-slate-900/40',
                badgeTone: 'bg-slate-200 dark:bg-slate-800 text-slate-700 dark:text-slate-300',
                iconTone: 'bg-slate-700 text-white',
            };
        }
        return {
            badge: 'متصل بـ GitHub • النظام محدّث',
            icon: CheckCircle2,
            cardTone: 'border-emerald-200 dark:border-emerald-900/50 bg-emerald-50/40 dark:bg-emerald-950/20',
            badgeTone: 'bg-emerald-100 dark:bg-emerald-900/50 text-emerald-800 dark:text-emerald-300',
            iconTone: 'bg-emerald-600 text-white',
        };
    })();

    const StatusIcon = statusConfig.icon;
    const runtimeLabel = isDesktop || updateInfo?.environment === 'desktop'
        ? 'تطبيق سطح المكتب (Windows)'
        : 'النسخة السحابية / الويب';
    const repoName = updateInfo?.github_repo || DEFAULT_GITHUB_REPO;

    return (
        <div className="space-y-6 animate-in fade-in duration-300">
            {/* Hero Status Card */}
            <div className={`p-6 sm:p-8 rounded-3xl border shadow-sm space-y-6 transition-all ${statusConfig.cardTone}`}>
                <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-6">
                    <div className="flex items-start gap-4">
                        <div className={`w-14 h-14 rounded-2xl flex items-center justify-center shrink-0 shadow-lg ${statusConfig.iconTone}`}>
                            <StatusIcon className={`w-7 h-7 ${checking ? 'animate-spin' : ''}`} />
                        </div>
                        <div className="space-y-1.5">
                            <div className="flex items-center gap-2.5 flex-wrap">
                                <h2 className="text-xl font-black text-gray-900 dark:text-white">
                                    مركز تحديثات نظام RestoSystem
                                </h2>
                                <span className={`text-xs font-black px-3 py-1 rounded-full ${statusConfig.badgeTone}`}>
                                    {statusConfig.badge}
                                </span>
                            </div>
                            <p className="text-sm font-bold text-gray-600 dark:text-gray-300">
                                {checking
                                    ? 'جاري الاتصال بخادم GitHub للتحقق من توفر إصدارات وتحديثات جديدة...'
                                    : (updateInfo?.message || 'إدارة إصدارات النظام وتحديثات الأداء وقاعدة البيانات.')}
                            </p>
                            {updateInfo?.release_notes && !checking && (
                                <p className="text-xs text-gray-500 dark:text-gray-400 font-medium pt-1 whitespace-pre-line">
                                    {updateInfo.release_notes}
                                </p>
                            )}
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-3 shrink-0">
                        <button
                            type="button"
                            onClick={handleCheckUpdates}
                            disabled={checking}
                            className="flex items-center justify-center gap-2 px-5 py-3 bg-indigo-600 hover:bg-indigo-700 disabled:opacity-60 text-white rounded-2xl font-black text-xs sm:text-sm shadow-md shadow-indigo-600/20 transition-all cursor-pointer"
                        >
                            <RefreshCw className={`w-4 h-4 ${checking ? 'animate-spin' : ''}`} />
                            <span>{checking ? 'جاري الفحص...' : 'فحص التحديثات الآن'}</span>
                        </button>

                        {updateInfo?.download_url && (
                            <button
                                type="button"
                                onClick={handleDownloadUpdate}
                                disabled={downloadState?.status === 'downloading'}
                                className={`flex items-center justify-center gap-2 px-5 py-3 rounded-2xl font-black text-xs sm:text-sm transition-all shadow-sm cursor-pointer disabled:opacity-70 ${
                                    updateInfo.update_available
                                        ? 'bg-emerald-600 hover:bg-emerald-700 text-white shadow-emerald-600/25'
                                        : 'bg-white dark:bg-gray-800 hover:bg-gray-50 dark:hover:bg-gray-700 text-gray-800 dark:text-gray-200 border border-gray-200 dark:border-gray-700'
                                }`}
                            >
                                {downloadState?.status === 'downloading' ? (
                                    <>
                                        <Loader2 className="w-4 h-4 animate-spin" />
                                        <span>جاري التحميل ({downloadState.percent}%)...</span>
                                    </>
                                ) : updateInfo.update_available ? (
                                    <>
                                        <Download className="w-4 h-4" />
                                        <span>تحميل الإصدار v{updateInfo.latest_version}</span>
                                    </>
                                ) : (
                                    <>
                                        <ExternalLink className="w-4 h-4" />
                                        <span>إصدارات GitHub</span>
                                    </>
                                )}
                            </button>
                        )}
                    </div>
                </div>

                {/* Live Download & Installer Progress Panel */}
                {downloadState && downloadState.status !== 'idle' && (
                    <div className="p-4 sm:p-5 rounded-2xl bg-white/95 dark:bg-gray-900/80 border border-emerald-200 dark:border-emerald-900/60 space-y-3 shadow-sm">
                        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                            <div className="flex items-center gap-2.5">
                                {downloadState.status === 'downloading' ? (
                                    <Loader2 className="w-5 h-5 text-indigo-600 animate-spin shrink-0" />
                                ) : downloadState.status === 'completed' ? (
                                    <CheckCircle2 className="w-5 h-5 text-emerald-600 shrink-0" />
                                ) : (
                                    <AlertCircle className="w-5 h-5 text-rose-600 shrink-0" />
                                )}
                                <div>
                                    <p className="text-xs sm:text-sm font-black text-gray-900 dark:text-white">
                                        {downloadState.message}
                                    </p>
                                    {downloadState.file_path && (
                                        <p className="text-[11px] font-mono text-gray-500 dark:text-gray-400 mt-0.5 break-all" dir="ltr">
                                            {downloadState.file_path}
                                        </p>
                                    )}
                                </div>
                            </div>

                            <div className="flex items-center gap-2 shrink-0">
                                {downloadState.status === 'completed' && (
                                    <button
                                        type="button"
                                        onClick={handleLaunchInstaller}
                                        disabled={launchingInstaller}
                                        className="inline-flex items-center gap-2 px-4 py-2.5 bg-emerald-600 hover:bg-emerald-700 disabled:opacity-60 text-white rounded-xl font-black text-xs shadow-md shadow-emerald-600/20 cursor-pointer transition-all"
                                    >
                                        <Rocket className={`w-4 h-4 ${launchingInstaller ? 'animate-bounce' : ''}`} />
                                        <span>{launchingInstaller ? 'جاري تشغيل المثبّت...' : 'تثبيت التحديث الآن'}</span>
                                    </button>
                                )}

                                {updateInfo?.download_url && (
                                    <button
                                        type="button"
                                        onClick={() => handleOpenExternalUrl(updateInfo.download_url)}
                                        className="inline-flex items-center gap-1.5 px-3.5 py-2.5 bg-gray-100 dark:bg-gray-800 hover:bg-gray-200 dark:hover:bg-gray-700 text-gray-700 dark:text-gray-200 rounded-xl font-bold text-xs cursor-pointer transition-all"
                                    >
                                        <FolderOpen className="w-3.5 h-3.5" />
                                        <span>فتح عبر المتصفح</span>
                                    </button>
                                )}
                            </div>
                        </div>

                        {(downloadState.status === 'downloading' || downloadState.status === 'completed') && (
                            <div className="space-y-1.5">
                                <div className="w-full h-2.5 bg-gray-200 dark:bg-gray-800 rounded-full overflow-hidden">
                                    <div
                                        className={`h-full rounded-full transition-all duration-300 ${
                                            downloadState.status === 'completed' ? 'bg-emerald-500' : 'bg-indigo-600'
                                        }`}
                                        style={{ width: `${Math.max(4, Math.min(100, downloadState.percent || 0))}%` }}
                                    />
                                </div>
                                <div className="flex items-center justify-between text-[11px] font-bold text-gray-500 dark:text-gray-400 font-mono" dir="ltr">
                                    <span>
                                        {formatBytes(downloadState.downloaded_bytes)}
                                        {downloadState.total_bytes > 0 ? ` / ${formatBytes(downloadState.total_bytes)}` : ''}
                                    </span>
                                    <span>{downloadState.percent}%</span>
                                </div>
                            </div>
                        )}

                        {downloadState.status === 'error' && downloadState.error && (
                            <p className="text-[11px] font-mono text-rose-600 dark:text-rose-400" dir="ltr">
                                {downloadState.error}
                            </p>
                        )}
                    </div>
                )}

                {actionNotice && (
                    <div
                        className={`p-3.5 rounded-2xl border flex items-center gap-2.5 text-xs font-bold ${
                            actionNotice.type === 'success'
                                ? 'bg-emerald-50 dark:bg-emerald-950/30 border-emerald-200 dark:border-emerald-900/50 text-emerald-800 dark:text-emerald-300'
                                : actionNotice.type === 'error'
                                    ? 'bg-rose-50 dark:bg-rose-950/30 border-rose-200 dark:border-rose-900/50 text-rose-700 dark:text-rose-300'
                                    : 'bg-indigo-50 dark:bg-indigo-950/30 border-indigo-200 dark:border-indigo-900/50 text-indigo-700 dark:text-indigo-300'
                        }`}
                    >
                        {actionNotice.type === 'success' ? (
                            <CheckCircle2 className="w-4 h-4 shrink-0" />
                        ) : (
                            <AlertCircle className="w-4 h-4 shrink-0" />
                        )}
                        <span>{actionNotice.text}</span>
                    </div>
                )}

                {/* GitHub Live Connection Strip */}
                <div className="p-4 rounded-2xl bg-white/85 dark:bg-gray-900/60 border border-gray-200/80 dark:border-gray-700/70 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                    <div className="flex items-center gap-3 flex-wrap">
                        <span className={`inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-xs font-black ${
                            updateInfo?.github_connected
                                ? 'bg-emerald-100 dark:bg-emerald-900/50 text-emerald-700 dark:text-emerald-300'
                                : 'bg-slate-200 dark:bg-slate-800 text-slate-600 dark:text-slate-300'
                        }`}>
                            {updateInfo?.github_connected ? <Wifi className="w-3.5 h-3.5" /> : <WifiOff className="w-3.5 h-3.5" />}
                            {updateInfo?.github_connected ? 'مرتبط بخادم GitHub' : 'غير متصل بخادم GitHub'}
                        </span>
                        <button
                            type="button"
                            onClick={() => handleOpenExternalUrl(`https://github.com/${repoName}`)}
                            className="inline-flex items-center gap-1.5 text-xs font-mono font-bold text-indigo-600 dark:text-indigo-400 hover:underline cursor-pointer"
                            dir="ltr"
                        >
                            <GitBranch className="w-3.5 h-3.5" />
                            <span>{repoName}</span>
                        </button>
                        {updateInfo?.latest_commit_sha && (
                            <span className="text-[11px] font-mono font-bold px-2 py-0.5 rounded-md bg-indigo-50 dark:bg-indigo-950/50 text-indigo-700 dark:text-indigo-300" dir="ltr">
                                #{updateInfo.latest_commit_sha}
                            </span>
                        )}
                    </div>

                    {updateInfo?.latest_build_url && (
                        <button
                            type="button"
                            onClick={() => handleOpenExternalUrl(updateInfo.latest_build_url)}
                            className="inline-flex items-center gap-1.5 text-xs font-black text-gray-600 dark:text-gray-300 hover:text-indigo-600 dark:hover:text-indigo-400 transition-colors shrink-0 cursor-pointer"
                        >
                            <span>بناءات Windows (GitHub Actions)</span>
                            <ExternalLink className="w-3.5 h-3.5" />
                        </button>
                    )}
                </div>

                {updateInfo?.error_detail && !updateInfo.github_connected && (
                    <div className="p-3 bg-amber-50 dark:bg-amber-950/30 border border-amber-200 dark:border-amber-900/50 rounded-xl text-[11px] font-mono text-amber-800 dark:text-amber-300" dir="ltr">
                        GitHub Check Detail: {updateInfo.error_detail}
                    </div>
                )}

                {checkError && (
                    <div className="p-4 bg-rose-50 dark:bg-rose-950/30 border border-rose-200 dark:border-rose-900/50 rounded-2xl flex items-center gap-3 text-rose-700 dark:text-rose-300 text-xs font-bold">
                        <AlertCircle className="w-5 h-5 shrink-0" />
                        <span>{checkError}</span>
                    </div>
                )}

                {/* System Metadata Grid */}
                <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5 pt-1">
                    <div className="p-4 rounded-2xl bg-white/80 dark:bg-gray-800/80 border border-gray-100 dark:border-gray-700/60">
                        <div className="flex items-center gap-2 text-xs font-bold text-gray-500 dark:text-gray-400">
                            <Layers className="w-4 h-4 text-indigo-500" />
                            <span>الإصدار الحالي</span>
                        </div>
                        <p className="text-lg font-black text-gray-900 dark:text-white font-mono mt-1.5" dir="ltr">
                            v{updateInfo?.current_version || '1.0.0'}
                        </p>
                    </div>

                    <div className="p-4 rounded-2xl bg-white/80 dark:bg-gray-800/80 border border-gray-100 dark:border-gray-700/60">
                        <div className="flex items-center gap-2 text-xs font-bold text-gray-500 dark:text-gray-400">
                            {isDesktop || updateInfo?.environment === 'desktop' ? (
                                <Monitor className="w-4 h-4 text-emerald-500" />
                            ) : (
                                <Globe className="w-4 h-4 text-emerald-500" />
                            )}
                            <span>بيئة التشغيل</span>
                        </div>
                        <p className="text-sm font-black text-gray-900 dark:text-white mt-2">
                            {runtimeLabel}
                        </p>
                    </div>

                    <div className="p-4 rounded-2xl bg-white/80 dark:bg-gray-800/80 border border-gray-100 dark:border-gray-700/60">
                        <div className="flex items-center gap-2 text-xs font-bold text-gray-500 dark:text-gray-400">
                            <Database className="w-4 h-4 text-amber-500" />
                            <span>محرك قاعدة البيانات</span>
                        </div>
                        <p className="text-sm font-black text-gray-900 dark:text-white font-mono mt-2">
                            {updateInfo?.database_engine || 'جاري التحقق...'}
                        </p>
                    </div>

                    <div className="p-4 rounded-2xl bg-white/80 dark:bg-gray-800/80 border border-gray-100 dark:border-gray-700/60">
                        <div className="flex items-center gap-2 text-xs font-bold text-gray-500 dark:text-gray-400">
                            <Clock className="w-4 h-4 text-sky-500" />
                            <span>آخر فحص للتحديثات</span>
                        </div>
                        <p className="text-xs font-black text-gray-900 dark:text-white mt-2">
                            {formatCheckedTime(updateInfo?.checked_at)}
                        </p>
                    </div>
                </div>
            </div>

            {/* Database Maintenance & Schema Updates Card */}
            <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-4">
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                    <div className="flex items-start gap-3.5">
                        <div className="w-12 h-12 rounded-2xl bg-emerald-50 dark:bg-emerald-950/40 text-emerald-600 dark:text-emerald-400 flex items-center justify-center shrink-0">
                            <ShieldCheck className="w-6 h-6" />
                        </div>
                        <div>
                            <h3 className="font-black text-base text-gray-900 dark:text-white">
                                فحص وتحديث بنية قاعدة البيانات (Database Sync)
                            </h3>
                            <p className="text-xs text-gray-500 dark:text-gray-400 font-medium mt-1">
                                عند تثبيت أي تحديث جديد للنظام، يمكنك تطبيق أي جداول أو حقول جديدة بأمان دون التأثير على بيانات المبيعات والمخزون.
                            </p>
                        </div>
                    </div>

                    <button
                        type="button"
                        onClick={handleApplyMigrations}
                        disabled={migrating}
                        className="flex items-center justify-center gap-2 px-5 py-2.5 bg-emerald-600 hover:bg-emerald-700 disabled:opacity-60 text-white rounded-xl font-black text-xs shadow-sm transition-all cursor-pointer shrink-0"
                    >
                        <Database className={`w-4 h-4 ${migrating ? 'animate-spin' : ''}`} />
                        <span>{migrating ? 'جاري تحديث القاعدة...' : 'فحص وتحديث قاعدة البيانات'}</span>
                    </button>
                </div>

                {migrationResult && (
                    <div className="p-4 bg-emerald-50 dark:bg-emerald-950/30 border border-emerald-200 dark:border-emerald-900/50 rounded-2xl space-y-1.5">
                        <div className="flex items-center gap-2 text-emerald-800 dark:text-emerald-300 text-xs font-black">
                            <CheckCircle2 className="w-4 h-4 shrink-0" />
                            <span>{migrationResult.message}</span>
                        </div>
                        {migrationResult.details && (
                            <pre className="text-[11px] font-mono text-emerald-900/80 dark:text-emerald-200/80 bg-white/70 dark:bg-gray-900/60 p-3 rounded-xl overflow-x-auto" dir="ltr">
                                {migrationResult.details}
                            </pre>
                        )}
                    </div>
                )}

                {migrationError && (
                    <div className="p-4 bg-rose-50 dark:bg-rose-950/30 border border-rose-200 dark:border-rose-900/50 rounded-2xl flex items-center gap-2.5 text-rose-700 dark:text-rose-300 text-xs font-bold">
                        <AlertCircle className="w-4 h-4 shrink-0" />
                        <span>{migrationError}</span>
                    </div>
                )}
            </div>

            {/* Changelog History */}
            <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-5">
                <div className="flex items-center gap-3 pb-3 border-b border-gray-100 dark:border-gray-700">
                    <div className="w-10 h-10 rounded-2xl bg-indigo-50 dark:bg-indigo-950/40 text-indigo-600 dark:text-indigo-400 flex items-center justify-center">
                        <Sparkles className="w-5 h-5" />
                    </div>
                    <div>
                        <h3 className="font-black text-base text-gray-900 dark:text-white">
                            سجل الإصدارات والميزات المضافة
                        </h3>
                        <p className="text-xs text-gray-500 dark:text-gray-400 font-medium">
                            أبرز التحديثات والتحسينات المدمجة في إصدار نظام المقاهي والمطاعم
                        </p>
                    </div>
                </div>

                <div className="space-y-4">
                    {(updateInfo?.changelog || []).map((entry) => (
                        <div
                            key={entry.version}
                            className="p-5 rounded-2xl bg-gray-50/80 dark:bg-gray-900/40 border border-gray-100 dark:border-gray-800 space-y-3"
                        >
                            <div className="flex items-center justify-between gap-3 flex-wrap">
                                <div className="flex items-center gap-2.5">
                                    <span className="px-2.5 py-1 rounded-lg bg-indigo-600 text-white font-mono text-xs font-black" dir="ltr">
                                        v{entry.version}
                                    </span>
                                    <h4 className="font-black text-sm text-gray-900 dark:text-white">
                                        {entry.title}
                                    </h4>
                                </div>
                                <span className="text-xs font-bold text-gray-400 font-mono">
                                    {entry.date}
                                </span>
                            </div>
                            <ul className="space-y-2 pr-1">
                                {entry.highlights.map((item, idx) => (
                                    <li
                                        key={idx}
                                        className="flex items-start gap-2.5 text-xs font-bold text-gray-600 dark:text-gray-300 leading-relaxed"
                                    >
                                        <CheckCircle2 className="w-4 h-4 text-emerald-500 shrink-0 mt-0.5" />
                                        <span>{item}</span>
                                    </li>
                                ))}
                            </ul>
                        </div>
                    ))}
                </div>
            </div>
        </div>
    );
}
