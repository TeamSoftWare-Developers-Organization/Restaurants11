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
} from 'lucide-react';
import {
    settingsService,
    SystemUpdateInfo,
    ApplyMigrationsResult,
} from '@/services/settingsService';
import { isDesktopRuntime } from '@/lib/runtime';

export default function SystemUpdatesCenter() {
    const [updateInfo, setUpdateInfo] = useState<SystemUpdateInfo | null>(null);
    const [checking, setChecking] = useState<boolean>(true);
    const [checkError, setCheckError] = useState<string | null>(null);

    const [migrating, setMigrating] = useState<boolean>(false);
    const [migrationResult, setMigrationResult] = useState<ApplyMigrationsResult | null>(null);
    const [migrationError, setMigrationError] = useState<string | null>(null);
    const [isDesktop, setIsDesktop] = useState<boolean>(false);

    useEffect(() => {
        setIsDesktop(isDesktopRuntime());
    }, []);

    const handleCheckUpdates = useCallback(async () => {
        setChecking(true);
        setCheckError(null);
        try {
            const data = await settingsService.checkSystemUpdates();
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
                badge: 'جاري الفحص...',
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
                badge: 'الوضع المحلي (بدون إنترنت)',
                icon: WifiOff,
                cardTone: 'border-slate-200 dark:border-slate-700 bg-slate-50/70 dark:bg-slate-900/40',
                badgeTone: 'bg-slate-200 dark:bg-slate-800 text-slate-700 dark:text-slate-300',
                iconTone: 'bg-slate-700 text-white',
            };
        }
        return {
            badge: 'النظام محدّث لأحدث إصدار',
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
                                    ? 'جاري الاتصال بخادم التحديثات للتحقق من توفر إصدارات جديدة للمطاعم والمقاهي...'
                                    : (updateInfo?.message || 'إدارة إصدارات النظام وتحديثات الأداء وقاعدة البيانات.')}
                            </p>
                            {updateInfo?.release_notes && !checking && (
                                <p className="text-xs text-gray-500 dark:text-gray-400 font-medium pt-1">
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
                            <a
                                href={updateInfo.download_url}
                                target="_blank"
                                rel="noopener noreferrer"
                                className={`flex items-center justify-center gap-2 px-5 py-3 rounded-2xl font-black text-xs sm:text-sm transition-all shadow-sm ${
                                    updateInfo.update_available
                                        ? 'bg-emerald-600 hover:bg-emerald-700 text-white shadow-emerald-600/25'
                                        : 'bg-white dark:bg-gray-800 hover:bg-gray-50 dark:hover:bg-gray-700 text-gray-800 dark:text-gray-200 border border-gray-200 dark:border-gray-700'
                                }`}
                            >
                                {updateInfo.update_available ? (
                                    <>
                                        <Download className="w-4 h-4" />
                                        <span>تحميل الإصدار v{updateInfo.latest_version}</span>
                                    </>
                                ) : (
                                    <>
                                        <ExternalLink className="w-4 h-4" />
                                        <span>صفحة الإصدارات</span>
                                    </>
                                )}
                            </a>
                        )}
                    </div>
                </div>

                {checkError && (
                    <div className="p-4 bg-rose-50 dark:bg-rose-950/30 border border-rose-200 dark:border-rose-900/50 rounded-2xl flex items-center gap-3 text-rose-700 dark:text-rose-300 text-xs font-bold">
                        <AlertCircle className="w-5 h-5 shrink-0" />
                        <span>{checkError}</span>
                    </div>
                )}

                {/* System Metadata Grid */}
                <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5 pt-2">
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
