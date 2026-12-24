'use client';

import React, { useState, useEffect, useRef } from 'react';
import {
    Settings,
    Store,
    CreditCard,
    Activity,
    Save,
    RefreshCcw,
    AlertCircle,
    CheckCircle2,
    Globe,
    Phone,
    MapPin,
    Percent,
    Banknote,
    FileText,
    Upload,
    Trash2,
    Camera,
    User,
    Mail,
    FileCheck2,
    Hash,
    Sparkles,
    Link as LinkIcon,
    Printer,
    QrCode,
    Receipt,
    RotateCcw as RotateCcwIcon,
    Layers,
    Key,
    Database,
    Network,
    Cable,
    Clock,
    Keyboard,
    DownloadCloud
} from 'lucide-react';
import Sidebar from '@/components/Sidebar';
import { useSettingsStore } from '@/store/settingsStore';
import { confirmDialog, alertDialog } from '@/store/modalStore';
import { useUIStore } from '@/store/uiStore';
import { useAuthStore } from '@/store/authStore';
import { licenseService } from '@/services/licenseService';
import { RestaurantSettings } from '@/services/settingsService';
import { attendanceService } from '@/services/attendanceService';
import { isDesktopRuntime } from '@/lib/runtime';
import InvoiceLivePreview from '@/components/invoices/InvoiceLivePreview';
import SuperDevKeyGenerator from '@/components/settings/SuperDevKeyGenerator';
import SuperDevPostgresGuide from '@/components/settings/SuperDevPostgresGuide';
import SystemShortcutsGuide from '@/components/settings/SystemShortcutsGuide';
import SystemUpdatesCenter from '@/components/settings/SystemUpdatesCenter';



export default function SettingsPage() {
    const { isSidebarCollapsed } = useUIStore();
    const {
        settings,
        loading,
        updateSettings,
        uploadLogo,
        removeLogo,
        fetchSettings,
        error: storeError
    } = useSettingsStore();

    const [saving, setSaving] = useState(false);
    const [uploadingLogo, setUploadingLogo] = useState(false);
    const [localError, setLocalError] = useState<string | null>(null);
    const [success, setSuccess] = useState(false);
    const [activeTab, setActiveTab] = useState<'general' | 'financial' | 'invoices' | 'operational' | 'shortcuts' | 'updates' | 'superdev'>('general');
    const [isDesktop, setIsDesktop] = useState(false);
    const [superDevSubTab, setSuperDevSubTab] = useState<'keys' | 'database' | 'biometrics'>('database');
    const [isTestingBiometric, setIsTestingBiometric] = useState(false);
    const [biometricTestResult, setBiometricTestResult] = useState<{
        status: 'idle' | 'online' | 'offline';
        message?: string;
        deviceInfo?: any;
        openPorts?: number[];
        is_backup_port?: boolean;
    }>({ status: 'idle' });

    const handleTestBiometricConnection = async () => {
        setIsTestingBiometric(true);
        setBiometricTestResult({ status: 'idle' });
        try {
            const ip = localSettings?.biometric_device_ip || '192.168.1.201';
            const port = localSettings?.biometric_device_port || 4370;
            const res = await attendanceService.testEthernetDevice(ip, port);
            setBiometricTestResult({
                status: 'online',
                message: res.message || `تم الاتصال بنجاح بجهاز البصمة الشبكي على العنوان ${ip}:${res.port || port}`,
                deviceInfo: res.device_info,
                openPorts: res.open_ports,
                is_backup_port: res.is_backup_port
            });
        } catch (err: any) {
            const errDetail = err.response?.data?.message || err.message || 'تعذر الاتصال بجهاز البصمة. تأكد من توصيل كابل الإيثرنت ومطابقة IP الجهاز.';
            setBiometricTestResult({
                status: 'offline',
                message: errDetail
            });
        } finally {
            setIsTestingBiometric(false);
        }
    };
    const [showPostgresGuideInOperational, setShowPostgresGuideInOperational] = useState(false);

    // SuperDev Access Verification (ظافر وأيوب فقط)
    const { user } = useAuthStore();
    const [isSuperDev, setIsSuperDev] = useState(false);
    const [superDevName, setSuperDevName] = useState<string>('');
    const [currentMachineId, setCurrentMachineId] = useState<string>('');

    // Device Authorization Modal (حصري للمطورين الفائقين لاعتماد أجهزتهم)
    const [showPairingModal, setShowPairingModal] = useState(false);
    const [pairPasscode, setPairPasscode] = useState('');
    const [pairLoading, setPairLoading] = useState(false);
    const [pairError, setPairError] = useState<string | null>(null);
    const [pairSuccess, setPairSuccess] = useState<string | null>(null);
    const [secretClickCount, setSecretClickCount] = useState(0);

    const [localSettings, setLocalSettings] = useState<RestaurantSettings | null>(null);
    const fileInputRef = useRef<HTMLInputElement>(null);

    // فحص صلاحية وصلاحية الجهاز للمطورين الفائقين (ظافر وأيوب حصرياً — ملغاة في نسخة سطح المكتب)
    const verifySuperDev = () => {
        if (isDesktopRuntime()) {
            setIsSuperDev(false);
            return;
        }

        const uname = (user?.username || '').trim().toLowerCase();
        const allowedUnames = [
            'zafer', 'ayoub', 'zafer12', 
            'zafer@restoerp.dev', 'ayoub@restoerp.dev', 
            'zafer@admin.com', 'zaefrali90@gmail.com'
        ];
        const isCandidate = allowedUnames.includes(uname) || (user?.permissions as any)?.is_superdev === true;

        if (isCandidate && uname !== 'admin') {
            licenseService.checkSuperDevAccess()
                .then((res) => {
                    if (res?.is_superdev) {
                        setIsSuperDev(true);
                        setSuperDevName(res.developer_name || user?.first_name || 'SuperDev');
                    } else {
                        setIsSuperDev(false);
                    }
                })
                .catch(() => {
                    setIsSuperDev(false);
                });
        } else {
            setIsSuperDev(false);
        }
    };

    useEffect(() => {
        const desktopMode = isDesktopRuntime();
        setIsDesktop(desktopMode);

        // جلب معرف هذا الجهاز الحالي للمساعدة التلقائية
        licenseService.getLicenseStatus()
            .then((st) => {
                if (st?.machine_id) setCurrentMachineId(st.machine_id);
            })
            .catch(() => {});

        if (desktopMode) {
            setIsSuperDev(false);
            setShowPairingModal(false);
            return;
        }

        verifySuperDev();

        // اختصار لوحة المفاتيح السري للمطورين (Ctrl + Alt + Shift + D) — غير مفعل في نسخة سطح المكتب
        const handleKeyDown = (e: KeyboardEvent) => {
            if (e.ctrlKey && e.altKey && e.shiftKey && (e.key === 'D' || e.key === 'd')) {
                e.preventDefault();
                setShowPairingModal(true);
            }
        };

        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, [user]);

    const handleSecretTitleClick = () => {
        if (isDesktopRuntime()) return;
        const newCount = secretClickCount + 1;
        setSecretClickCount(newCount);
        if (newCount >= 5) {
            setSecretClickCount(0);
            setShowPairingModal(true);
        }
    };

    const handleAuthorizeDeviceSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!pairPasscode.trim()) {
            setPairError('يرجى إدخال الرمز السري الفائق.');
            return;
        }

        try {
            setPairLoading(true);
            setPairError(null);
            setPairSuccess(null);

            const res = await licenseService.authorizeSuperDevDevice(pairPasscode.trim(), user?.username || 'superdev');
            setPairSuccess(res.message);
            verifySuperDev();
            setTimeout(() => {
                setShowPairingModal(false);
                setPairPasscode('');
                setPairSuccess(null);
            }, 2000);
        } catch (err: any) {
            setPairError(err?.response?.data?.message || 'فشل في اعتماد الجهاز. تأكد من صحة الرمز السري.');
        } finally {
            setPairLoading(false);
        }
    };

    useEffect(() => {
        if (!settings) {
            fetchSettings();
        } else {
            setLocalSettings(settings);
        }
    }, [settings, fetchSettings]);

    const getFullLogoUrl = (path?: string) => {
        if (!path) return null;
        if (path.startsWith('http://') || path.startsWith('https://')) return path;
        const baseApi = process.env.NEXT_PUBLIC_API_URL || 'http://127.0.0.1:8000/api';
        const baseUrl = baseApi.replace(/\/api\/?$/, '');
        return `${baseUrl}${path.startsWith('/') ? '' : '/'}${path}`;
    };

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!localSettings) return;

        try {
            setSaving(true);
            setLocalError(null);
            setSuccess(false);
            await updateSettings(localSettings);
            setSuccess(true);
            setTimeout(() => setSuccess(false), 3000);
        } catch (err: any) {
            console.error('Failed to save settings:', err);
            setLocalError('فشل في حفظ الإعدادات.');
        } finally {
            setSaving(false);
        }
    };

    const handleLogoFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
        const file = e.target.files?.[0];
        if (!file) return;

        if (file.size > 5 * 1024 * 1024) {
            setLocalError('حجم الصورة كبير جداً، الحد الأقصى المسموح به 5 ميجابايت.');
            return;
        }

        try {
            setUploadingLogo(true);
            setLocalError(null);
            await uploadLogo(file);
            setSuccess(true);
            setTimeout(() => setSuccess(false), 3000);
        } catch (err: any) {
            console.error('Failed to upload logo:', err);
            setLocalError('فشل في رفع الشعار. يرجى التأكد من صلاحية ملف الصورة.');
        } finally {
            setUploadingLogo(false);
            if (fileInputRef.current) {
                fileInputRef.current.value = '';
            }
        }
    };

    const handleRemoveLogo = async () => {
        const confirmed = await confirmDialog({
            title: 'حذف شعار المطعم',
            message: 'هل أنت متأكد من رغبتك في حذف شعار المطعم؟',
            confirmText: 'نعم، حذف الشعار',
            cancelText: 'إلغاء',
            variant: 'danger',
        });
        if (!confirmed) return;

        try {
            setUploadingLogo(true);
            setLocalError(null);
            await removeLogo();
            setSuccess(true);
            setTimeout(() => setSuccess(false), 3000);
        } catch (err: any) {
            console.error('Failed to remove logo:', err);
            setLocalError('فشل في إزالة الشعار.');
        } finally {
            setUploadingLogo(false);
        }
    };

    const handleChange = (field: keyof RestaurantSettings, value: any) => {
        if (!localSettings) return;
        setLocalSettings({ ...localSettings, [field]: value });
    };

    const displayError = localError || storeError;
    const currentLogoUrl = getFullLogoUrl(localSettings?.logo);

    if (loading && !localSettings) {
        return (
            <div className="flex flex-col lg:flex-row min-h-screen bg-gray-50 dark:bg-gray-900 w-full min-w-0" dir="rtl">
                <Sidebar />
                <main className={`flex-1 min-w-0 mr-0 ${isSidebarCollapsed ? 'lg:mr-20' : 'lg:mr-64'} p-6 sm:p-8 flex items-center justify-center transition-all duration-300`}>
                    <div className="flex flex-col items-center gap-4">
                        <RefreshCcw className="w-10 h-10 text-indigo-600 animate-spin" />
                        <p className="text-gray-500 font-bold">جاري تحميل الإعدادات...</p>
                    </div>
                </main>
            </div>
        );
    }

    return (
        <div className="flex flex-col lg:flex-row min-h-screen bg-gray-50 dark:bg-gray-900 w-full min-w-0" dir="rtl">
            <Sidebar />

            <main className={`flex-1 min-w-0 mr-0 ${isSidebarCollapsed ? 'lg:mr-20' : 'lg:mr-64'} p-3.5 sm:p-6 lg:p-8 transition-all duration-300`}>
                <div className="max-w-6xl mx-auto">
                    {/* Header */}
                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 mb-6 sm:mb-8">
                        <div>
                            <h1
                                onClick={handleSecretTitleClick}
                                className="text-2xl sm:text-3xl font-black text-gray-900 dark:text-white flex items-center gap-3 select-none cursor-default"
                                title="الإعدادات العامة"
                            >
                                <Settings className="w-7 h-7 sm:w-8 sm:h-8 text-indigo-600 shrink-0" />
                                الإعدادات العامة
                            </h1>
                            <p className="text-gray-500 dark:text-gray-400 font-medium text-xs sm:text-sm mt-1">
                                تخصيص هوية وشعار المطعم، البيانات المالية، قوالب وتصاميم الفواتير، والخيارات التشغيلية
                            </p>
                        </div>

                        {activeTab !== 'superdev' && activeTab !== 'updates' && (
                            <button
                                onClick={handleSave}
                                disabled={saving}
                                className="flex items-center justify-center gap-2 px-6 py-3 bg-indigo-600 hover:bg-indigo-700 disabled:bg-indigo-400 text-white rounded-2xl font-bold text-sm sm:text-base shadow-lg shadow-indigo-600/20 transition-all transform active:scale-95 w-full sm:w-auto shrink-0 cursor-pointer"
                            >
                                {saving ? <RefreshCcw className="w-5 h-5 animate-spin" /> : <Save className="w-5 h-5" />}
                                {saving ? 'جاري الحفظ...' : 'حفظ التغييرات'}
                            </button>
                        )}
                    </div>

                    {/* Feedback Messages */}
                    {displayError && (
                        <div className="mb-6 p-4 bg-rose-50 dark:bg-rose-900/10 border border-rose-100 dark:border-rose-900/20 rounded-2xl flex items-center gap-3 text-rose-600 dark:text-rose-400 font-bold text-sm">
                            <AlertCircle className="w-5 h-5 flex-shrink-0" />
                            {displayError}
                        </div>
                    )}
                    {success && (
                        <div className="mb-6 p-4 bg-emerald-50 dark:bg-emerald-900/10 border border-emerald-100 dark:border-emerald-900/20 rounded-2xl flex items-center gap-3 text-emerald-600 dark:text-emerald-400 font-bold text-sm animate-in fade-in slide-in-from-top-2">
                            <CheckCircle2 className="w-5 h-5 flex-shrink-0" />
                            تم حفظ وتحديث الإعدادات بنجاح!
                        </div>
                    )}

                    {/* Tabs Navigation */}
                    <div className={`grid grid-cols-2 sm:grid-cols-3 ${!isDesktop && isSuperDev ? 'lg:grid-cols-7' : 'lg:grid-cols-6'} p-1.5 bg-gray-100 dark:bg-gray-800/50 rounded-2xl mb-6 sm:mb-8 gap-1.5`}>
                        <button
                            type="button"
                            onClick={() => setActiveTab('general')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'general'
                                    ? 'bg-white dark:bg-gray-700 text-indigo-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <Store className="w-4 h-4 shrink-0" />
                            بيانات المطعم والشعار
                        </button>
                        <button
                            type="button"
                            onClick={() => setActiveTab('financial')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'financial'
                                    ? 'bg-white dark:bg-gray-700 text-indigo-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <CreditCard className="w-4 h-4 shrink-0" />
                            الماليات والسجل التجاري
                        </button>
                        <button
                            type="button"
                            onClick={() => setActiveTab('invoices')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'invoices'
                                    ? 'bg-white dark:bg-gray-700 text-indigo-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <Printer className="w-4 h-4 shrink-0 text-amber-500" />
                            تصاميم الفواتير والطباعة 🌟
                        </button>
                        <button
                            type="button"
                            onClick={() => setActiveTab('operational')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'operational'
                                    ? 'bg-white dark:bg-gray-700 text-indigo-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <Globe className="w-4 h-4 shrink-0" />
                            التشغيل والتوصيل
                        </button>
                        <button
                            type="button"
                            onClick={() => setActiveTab('shortcuts')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'shortcuts'
                                    ? 'bg-white dark:bg-gray-700 text-indigo-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <Keyboard className="w-4 h-4 shrink-0 text-indigo-500" />
                            اختصارات لوحة المفاتيح
                        </button>
                        <button
                            type="button"
                            onClick={() => setActiveTab('updates')}
                            className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-bold text-xs sm:text-sm transition-all cursor-pointer ${
                                activeTab === 'updates'
                                    ? 'bg-white dark:bg-gray-700 text-emerald-600 shadow-sm'
                                    : 'text-gray-500 hover:bg-white/50 dark:hover:bg-gray-700/30'
                            }`}
                        >
                            <DownloadCloud className="w-4 h-4 shrink-0 text-emerald-500" />
                            مركز التحديثات
                        </button>
                        {!isDesktop && isSuperDev && (
                            <button
                                type="button"
                                onClick={() => setActiveTab('superdev')}
                                className={`flex items-center justify-center gap-2 py-2.5 sm:py-3 px-3 rounded-xl font-black text-xs sm:text-sm transition-all cursor-pointer col-span-2 sm:col-span-1 ${
                                    activeTab === 'superdev'
                                        ? 'bg-gradient-to-r from-amber-500 to-yellow-500 text-slate-950 shadow-md shadow-amber-500/30'
                                        : 'text-amber-600 dark:text-amber-400 bg-amber-50/70 dark:bg-amber-950/20 border border-amber-300 dark:border-amber-800/50 hover:bg-amber-100 dark:hover:bg-amber-950/40'
                                }`}
                            >
                                <Key className="w-4 h-4 shrink-0 text-amber-500" />
                                ⚡ لوحة SuperDev (ظافر & أيوب)
                            </button>
                        )}
                    </div>

                    {/* Form Content */}
                    <div className="space-y-6">
                        {/* General Tab */}
                        {activeTab === 'general' && (
                            <div className="space-y-6 animate-in fade-in duration-500">
                                {/* Logo Section */}
                                <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm">
                                    <h2 className="text-lg font-black text-gray-900 dark:text-white mb-2 flex items-center gap-2">
                                        <Camera className="w-5 h-5 text-indigo-600" />
                                        شعار المطعم (Logo)
                                    </h2>
                                    <p className="text-xs text-gray-500 dark:text-gray-400 mb-6">
                                        يظهر الشعار في رأس النظام، القوائم المطبوعة، وإيصالات وفواتير الزبائن
                                    </p>

                                    <div className="flex flex-col sm:flex-row items-center gap-6">
                                        {/* Logo Preview */}
                                        <div className="relative group w-32 h-32 rounded-2xl border-2 border-dashed border-indigo-200 dark:border-indigo-900/50 bg-indigo-50/50 dark:bg-indigo-950/20 flex items-center justify-center overflow-hidden shadow-inner flex-shrink-0">
                                            {currentLogoUrl ? (
                                                <img
                                                    src={currentLogoUrl}
                                                    alt="شعار المطعم"
                                                    className="w-full h-full object-contain p-2"
                                                />
                                            ) : (
                                                <div className="flex flex-col items-center text-center p-2 text-indigo-400">
                                                    <Store className="w-10 h-10 stroke-[1.5] mb-1" />
                                                    <span className="text-[10px] font-bold">لا يوجد شعار</span>
                                                </div>
                                            )}

                                            {uploadingLogo && (
                                                <div className="absolute inset-0 bg-black/60 backdrop-blur-xs flex items-center justify-center">
                                                    <RefreshCcw className="w-6 h-6 text-white animate-spin" />
                                                </div>
                                            )}
                                        </div>

                                        {/* Actions & Info */}
                                        <div className="flex-1 flex flex-col gap-3 w-full">
                                            <input
                                                type="file"
                                                ref={fileInputRef}
                                                onChange={handleLogoFileChange}
                                                accept="image/*"
                                                className="hidden"
                                            />

                                            <div className="flex flex-wrap items-center gap-3">
                                                <button
                                                    type="button"
                                                    onClick={() => fileInputRef.current?.click()}
                                                    disabled={uploadingLogo}
                                                    className="flex items-center gap-2 px-5 py-2.5 bg-indigo-600 hover:bg-indigo-700 text-white rounded-xl font-bold text-sm shadow-md shadow-indigo-600/20 transition-all cursor-pointer disabled:opacity-50"
                                                >
                                                    <Upload className="w-4 h-4" />
                                                    {currentLogoUrl ? 'تغيير الشعار' : 'رفع شعار جديد'}
                                                </button>

                                                {currentLogoUrl && (
                                                    <button
                                                        type="button"
                                                        onClick={handleRemoveLogo}
                                                        disabled={uploadingLogo}
                                                        className="flex items-center gap-2 px-4 py-2.5 bg-rose-50 hover:bg-rose-100 text-rose-600 dark:bg-rose-900/20 dark:hover:bg-rose-900/30 rounded-xl font-bold text-sm border border-rose-200 dark:border-rose-800 transition-all cursor-pointer disabled:opacity-50"
                                                    >
                                                        <Trash2 className="w-4 h-4" />
                                                        حذف الشعار
                                                    </button>
                                                )}
                                            </div>

                                            <span className="text-xs text-gray-400 font-medium">
                                                الصيغ المدعومة: PNG، JPG، WEBP أو SVG (بحد أقصى 5MB)
                                            </span>
                                        </div>
                                    </div>
                                </div>

                                {/* Basic Details Grid */}
                                <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <Store className="w-4 h-4 text-indigo-500" />
                                            اسم المطعم / المنشأة
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.name || ''}
                                            onChange={(e) => handleChange('name', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="مثال: مطعم الأندلس"
                                            required
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <User className="w-4 h-4 text-indigo-500" />
                                            اسم المالك / المدير المسؤول
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.owner_name || ''}
                                            onChange={(e) => handleChange('owner_name', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="مثال: أ. محمد علي"
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <Phone className="w-4 h-4 text-indigo-500" />
                                            رقم الهاتف الأساسي
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.phone || ''}
                                            onChange={(e) => handleChange('phone', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="مثال: 091xxxxxxx"
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <Phone className="w-4 h-4 text-indigo-500" />
                                            رقم هاتف إضافي / للشكاوى
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.secondary_phone || ''}
                                            onChange={(e) => handleChange('secondary_phone', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="مثال: 092xxxxxxx"
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <Mail className="w-4 h-4 text-indigo-500" />
                                            البريد الإلكتروني الرسمي
                                        </label>
                                        <input
                                            type="email"
                                            value={localSettings?.email || ''}
                                            onChange={(e) => handleChange('email', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="contact@restaurant.com"
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <LinkIcon className="w-4 h-4 text-indigo-500" />
                                            الموقع الإلكتروني / صفحة السوشيال ميديا
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.website || ''}
                                            onChange={(e) => handleChange('website', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="https://facebook.com/myrestaurant"
                                        />
                                    </div>

                                    <div className="md:col-span-2 space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <Sparkles className="w-4 h-4 text-indigo-500" />
                                            نبذة عن المطعم أو الشعار الترويجي (Slogan)
                                        </label>
                                        <input
                                            type="text"
                                            value={localSettings?.bio || ''}
                                            onChange={(e) => handleChange('bio', e.target.value)}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                            placeholder="مثال: ألذ وأشهى المأكولات الشرقية والغربية بطابع أصيل"
                                        />
                                    </div>

                                    <div className="md:col-span-2 space-y-2">
                                        <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                            <MapPin className="w-4 h-4 text-indigo-500" />
                                            العنوان الجغرافي بالكامل
                                        </label>
                                        <textarea
                                            value={localSettings?.address || ''}
                                            onChange={(e) => handleChange('address', e.target.value)}
                                            rows={3}
                                            className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold resize-none"
                                            placeholder="المدينة، الشارع، المعلم البارز أو رقم المبنى..."
                                        />
                                    </div>
                                </div>
                            </div>
                        )}

                        {/* Financial & Legal Tab */}
                        {activeTab === 'financial' && (
                            <div className="grid grid-cols-1 md:grid-cols-2 gap-6 animate-in fade-in duration-500">
                                <div className="space-y-2">
                                    <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                        <Banknote className="w-4 h-4 text-emerald-500" />
                                        العملة الافتراضية
                                    </label>
                                    <input
                                        type="text"
                                        value={localSettings?.currency || ''}
                                        onChange={(e) => handleChange('currency', e.target.value)}
                                        className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                        placeholder="مثال: د.ل (دينار ليبي)"
                                        required
                                    />
                                </div>

                                <div className="space-y-2">
                                    <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                        <Percent className="w-4 h-4 text-emerald-500" />
                                        نسبة الضريبة (%)
                                    </label>
                                    <input
                                        type="number"
                                        step="0.01"
                                        value={localSettings?.tax_rate !== undefined && !isNaN(localSettings.tax_rate) ? localSettings.tax_rate : ''}
                                        onChange={(e) => {
                                            const val = parseFloat(e.target.value);
                                            handleChange('tax_rate', isNaN(val) ? 0 : val);
                                        }}
                                        className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                        required
                                    />
                                </div>

                                <div className="space-y-2">
                                    <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                        <Hash className="w-4 h-4 text-blue-500" />
                                        الرقم الضريبي
                                    </label>
                                    <input
                                        type="text"
                                        value={localSettings?.tax_number || ''}
                                        onChange={(e) => handleChange('tax_number', e.target.value)}
                                        className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                        placeholder="مثال: 300xxxxxxxxxxxx"
                                    />
                                </div>

                                <div className="space-y-2">
                                    <label className="text-sm font-bold text-gray-700 dark:text-gray-300 flex items-center gap-2">
                                        <FileCheck2 className="w-4 h-4 text-blue-500" />
                                        رقم السجل التجاري
                                    </label>
                                    <input
                                        type="text"
                                        value={localSettings?.commercial_record || ''}
                                        onChange={(e) => handleChange('commercial_record', e.target.value)}
                                        className="w-full px-5 py-3 rounded-xl border border-gray-200 dark:border-gray-800 bg-white dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-semibold"
                                        placeholder="مثال: 1010xxxxxx"
                                    />
                                </div>

                                <div className="md:col-span-2 p-5 bg-gradient-to-r from-indigo-50 to-blue-50 dark:from-indigo-950/20 dark:to-blue-950/20 rounded-2xl border border-indigo-100 dark:border-indigo-900/30">
                                    <p className="text-xs text-indigo-700 dark:text-indigo-300 font-bold leading-relaxed">
                                        💡 ملاحظة: تظهر بيانات السجل التجاري والرقم الضريبي والعملة الافتراضية ونسبة الضريبة تلقائياً على فواتير المشتريات وإيصالات المبيعات للزبائن طبقاً للوائح والمتطلبات القانونية.
                                    </p>
                                </div>
                            </div>
                        )}

                        {/* Invoices & Printing Tab 🌟 */}
                        {activeTab === 'invoices' && (
                            <div className="space-y-6 animate-in fade-in duration-500">
                                <div className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
                                    {/* Left (or Right in RTL): Configuration Controls */}
                                    <div className="lg:col-span-5 space-y-6">
                                        {/* 1. Sales Invoice Configuration */}
                                        <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-4">
                                            <div className="flex items-center gap-2.5 pb-2 border-b border-gray-100 dark:border-gray-700">
                                                <div className="w-8 h-8 rounded-xl bg-indigo-50 dark:bg-indigo-950/40 text-indigo-600 flex items-center justify-center">
                                                    <Receipt className="w-4 h-4" />
                                                </div>
                                                <div>
                                                    <h3 className="font-black text-sm text-gray-900 dark:text-white">فاتورة المبيعات (الكاشير و POS)</h3>
                                                    <p className="text-[11px] text-gray-400 font-medium">تخصيص القالب والطباعة للطلبات اليومية</p>
                                                </div>
                                            </div>

                                            {/* Template Choice */}
                                            <div className="space-y-2">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    مقاس ونوع الإيصال الافتراضي للمبيعات
                                                </label>
                                                <div className="grid grid-cols-1 gap-2">
                                                    {[
                                                        { id: 'thermal_80mm', title: 'إيصال حراري (80mm Thermal)', desc: 'المقاس القياسي لطابعات إيصالات الكاشير الرول الحراري (عرض 80mm مع هوامش صفرية)' },
                                                        { id: 'detailed_a4', title: 'فاتورة رسمية (A4 Official)', desc: 'فاتورة ضريبية كاملة بنموذج A4/A5 للشركات، الحفلات والطلبات الكبيرة' },
                                                    ].map((tmpl) => (
                                                        <label
                                                            key={tmpl.id}
                                                            onClick={() => handleChange('sales_invoice_template', tmpl.id)}
                                                            className={`p-3 rounded-xl border flex items-start gap-3 cursor-pointer transition-all ${
                                                                (localSettings?.sales_invoice_template || 'thermal_80mm') === tmpl.id
                                                                    ? 'border-indigo-600 bg-indigo-50/40 dark:bg-indigo-950/30 ring-1 ring-indigo-500/20'
                                                                    : 'border-gray-200 dark:border-gray-700 hover:border-gray-300'
                                                            }`}
                                                        >
                                                            <input
                                                                type="radio"
                                                                name="sales_template"
                                                                checked={(localSettings?.sales_invoice_template || 'thermal_80mm') === tmpl.id}
                                                                onChange={() => handleChange('sales_invoice_template', tmpl.id)}
                                                                className="mt-0.5 text-indigo-600 focus:ring-indigo-500"
                                                            />
                                                            <div>
                                                                <span className="font-black text-xs text-gray-900 dark:text-white block">{tmpl.title}</span>
                                                                <span className="text-[10px] text-gray-500 dark:text-gray-400 block">{tmpl.desc}</span>
                                                            </div>
                                                        </label>
                                                    ))}
                                                </div>
                                            </div>

                                            {/* Toggles */}
                                            <div className="pt-2 border-t border-gray-100 dark:border-gray-700 space-y-2.5">
                                                <label className="flex items-center justify-between text-xs font-bold text-gray-700 dark:text-gray-300 cursor-pointer">
                                                    <span>إظهار شعار المطعم على الإيصال الحراري</span>
                                                    <input
                                                        type="checkbox"
                                                        checked={localSettings?.show_logo_sales !== false}
                                                        onChange={(e) => handleChange('show_logo_sales', e.target.checked)}
                                                        className="w-4 h-4 text-indigo-600 rounded focus:ring-indigo-500 cursor-pointer"
                                                    />
                                                </label>


                                                <label className="flex items-center justify-between text-xs font-bold text-gray-700 dark:text-gray-300 cursor-pointer">
                                                    <span>طباعة تلقائية فور إتمام الدفع (POS)</span>
                                                    <input
                                                        type="checkbox"
                                                        checked={!!localSettings?.auto_print_on_checkout}
                                                        onChange={(e) => handleChange('auto_print_on_checkout', e.target.checked)}
                                                        className="w-4 h-4 text-indigo-600 rounded focus:ring-indigo-500"
                                                    />
                                                </label>
                                            </div>

                                            {/* Footer & Terms */}
                                            <div className="space-y-2 pt-2 border-t border-gray-100 dark:border-gray-700">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    رسالة تذييل فاتورة المبيعات
                                                </label>
                                                <input
                                                    type="text"
                                                    value={localSettings?.invoice_footer_message || ''}
                                                    onChange={(e) => handleChange('invoice_footer_message', e.target.value)}
                                                    className="w-full px-3.5 py-2 text-xs rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-semibold focus:ring-2 focus:ring-indigo-500 outline-none"
                                                    placeholder="مثال: شكراً لزيارتكم، نتمنى لكم يوماً سعيداً!"
                                                />
                                            </div>

                                            <div className="space-y-2">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    الشروط وسياسة الاسترجاع (أسفل الفاتورة)
                                                </label>
                                                <textarea
                                                    value={localSettings?.sales_invoice_terms || ''}
                                                    onChange={(e) => handleChange('sales_invoice_terms', e.target.value)}
                                                    rows={2}
                                                    className="w-full px-3.5 py-2 text-xs rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-semibold focus:ring-2 focus:ring-indigo-500 outline-none resize-none"
                                                    placeholder="مثال: الأسعار تشمل ضريبة القيمة المضافة • البضاعة المباعة تستبدل خلال 24 ساعة"
                                                />
                                            </div>
                                        </div>

                                        {/* 2. Purchase Invoice Configuration */}
                                        <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-4">
                                            <div className="flex items-center gap-2.5 pb-2 border-b border-gray-100 dark:border-gray-700">
                                                <div className="w-8 h-8 rounded-xl bg-emerald-50 dark:bg-emerald-950/40 text-emerald-600 flex items-center justify-center">
                                                    <Store className="w-4 h-4" />
                                                </div>
                                                <div>
                                                    <h3 className="font-black text-sm text-gray-900 dark:text-white">فاتورة الشراء وتوريد المخزون</h3>
                                                    <p className="text-[11px] text-gray-400 font-medium">سندات استلام المواد الخام من الموردين</p>
                                                </div>
                                            </div>

                                            <div className="space-y-2">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    قالب فاتورة الشراء
                                                </label>
                                                <div className="grid grid-cols-2 gap-2">
                                                    {[
                                                        { id: 'classic_clean', title: 'كلاسيكي منظم', desc: 'تنسيق أبيض أنيق مع ترويسة هادئة' },
                                                        { id: 'corporate_table', title: 'مؤسسي معتمد', desc: 'جدول أخضر زمردي مع مربعات التوقيع' },
                                                    ].map((tmpl) => (
                                                        <label
                                                            key={tmpl.id}
                                                            onClick={() => handleChange('purchase_invoice_template', tmpl.id)}
                                                            className={`p-2.5 rounded-xl border flex flex-col gap-1 cursor-pointer transition-all ${
                                                                (localSettings?.purchase_invoice_template || 'classic_clean') === tmpl.id
                                                                    ? 'border-emerald-600 bg-emerald-50/40 dark:bg-emerald-950/30'
                                                                    : 'border-gray-200 dark:border-gray-700 hover:border-gray-300'
                                                            }`}
                                                        >
                                                            <div className="flex items-center justify-between">
                                                                <span className="font-black text-xs text-gray-900 dark:text-white">{tmpl.title}</span>
                                                                <input
                                                                    type="radio"
                                                                    name="purchase_template"
                                                                    checked={(localSettings?.purchase_invoice_template || 'classic_clean') === tmpl.id}
                                                                    onChange={() => handleChange('purchase_invoice_template', tmpl.id)}
                                                                    className="text-emerald-600 focus:ring-emerald-500"
                                                                />
                                                            </div>
                                                            <span className="text-[10px] text-gray-500">{tmpl.desc}</span>
                                                        </label>
                                                    ))}
                                                </div>
                                            </div>

                                            <label className="flex items-center justify-between text-xs font-bold text-gray-700 dark:text-gray-300 cursor-pointer pt-1">
                                                <span>إظهار شعار المطعم في فواتير الشراء</span>
                                                <input
                                                    type="checkbox"
                                                    checked={localSettings?.show_logo_purchases !== false}
                                                    onChange={(e) => handleChange('show_logo_purchases', e.target.checked)}
                                                    className="w-4 h-4 text-emerald-600 rounded focus:ring-emerald-500"
                                                />
                                            </label>

                                            <div className="space-y-1.5">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    ملاحظات وشروط استلام المشتريات
                                                </label>
                                                <input
                                                    type="text"
                                                    value={localSettings?.purchase_invoice_terms || ''}
                                                    onChange={(e) => handleChange('purchase_invoice_terms', e.target.value)}
                                                    className="w-full px-3.5 py-2 text-xs rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-semibold focus:ring-2 focus:ring-emerald-500 outline-none"
                                                    placeholder="مثال: تم فحص واستلام البضاعة بحالة جيدة ومطابقتها لأمر الشراء"
                                                />
                                            </div>
                                        </div>

                                        {/* 3. Purchase Return Configuration */}
                                        <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-4">
                                            <div className="flex items-center gap-2.5 pb-2 border-b border-gray-100 dark:border-gray-700">
                                                <div className="w-8 h-8 rounded-xl bg-rose-50 dark:bg-rose-950/40 text-rose-600 flex items-center justify-center">
                                                    <RotateCcwIcon className="w-4 h-4" />
                                                </div>
                                                <div>
                                                    <h3 className="font-black text-sm text-gray-900 dark:text-white">سند إشعار مرتجع الشراء</h3>
                                                    <p className="text-[11px] text-gray-400 font-medium">إرجاع المواد للموردين والخصم من الحساب</p>
                                                </div>
                                            </div>

                                            <div className="space-y-2">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    قالب سند المرتجع
                                                </label>
                                                <div className="grid grid-cols-2 gap-2">
                                                    {[
                                                        { id: 'standard_voucher', title: 'سند إشعار قياسي', desc: 'سند رسمي معتمد لإشعار الخصم' },
                                                        { id: 'detailed_voucher', title: 'سند مرتجع تفصيلي', desc: 'تفاصيل أسباب الإرجاع لكل صنف' },
                                                    ].map((tmpl) => (
                                                        <label
                                                            key={tmpl.id}
                                                            onClick={() => handleChange('purchase_return_template', tmpl.id)}
                                                            className={`p-2.5 rounded-xl border flex flex-col gap-1 cursor-pointer transition-all ${
                                                                (localSettings?.purchase_return_template || 'standard_voucher') === tmpl.id
                                                                    ? 'border-rose-600 bg-rose-50/40 dark:bg-rose-950/30'
                                                                    : 'border-gray-200 dark:border-gray-700 hover:border-gray-300'
                                                            }`}
                                                        >
                                                            <div className="flex items-center justify-between">
                                                                <span className="font-black text-xs text-gray-900 dark:text-white">{tmpl.title}</span>
                                                                <input
                                                                    type="radio"
                                                                    name="return_template"
                                                                    checked={(localSettings?.purchase_return_template || 'standard_voucher') === tmpl.id}
                                                                    onChange={() => handleChange('purchase_return_template', tmpl.id)}
                                                                    className="text-rose-600 focus:ring-rose-500"
                                                                />
                                                            </div>
                                                            <span className="text-[10px] text-gray-500">{tmpl.desc}</span>
                                                        </label>
                                                    ))}
                                                </div>
                                            </div>

                                            <label className="flex items-center justify-between text-xs font-bold text-gray-700 dark:text-gray-300 cursor-pointer pt-1">
                                                <span>إظهار شعار المطعم في سندات المرتجع</span>
                                                <input
                                                    type="checkbox"
                                                    checked={localSettings?.show_logo_returns !== false}
                                                    onChange={(e) => handleChange('show_logo_returns', e.target.checked)}
                                                    className="w-4 h-4 text-rose-600 rounded focus:ring-rose-500"
                                                />
                                            </label>

                                            <div className="space-y-1.5">
                                                <label className="text-xs font-bold text-gray-700 dark:text-gray-300">
                                                    شروط واعتماد سند المرتجع
                                                </label>
                                                <input
                                                    type="text"
                                                    value={localSettings?.purchase_return_terms || ''}
                                                    onChange={(e) => handleChange('purchase_return_terms', e.target.value)}
                                                    className="w-full px-3.5 py-2 text-xs rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-semibold focus:ring-2 focus:ring-rose-500 outline-none"
                                                    placeholder="مثال: يعتبر هذا السند إشعار خصم رسمي ومطابقة لحساب المورد"
                                                />
                                            </div>
                                        </div>
                                    </div>

                                    {/* Right (or Left in RTL): Sticky Interactive Live Preview */}
                                    <div className="lg:col-span-7 sticky top-4">
                                        <InvoiceLivePreview settings={localSettings} />
                                    </div>
                                </div>
                            </div>
                        )}

                        {/* Operational Tab */}
                        {activeTab === 'operational' && (
                            <div className="space-y-6 animate-in fade-in duration-500">
                                <div className="grid grid-cols-1 md:grid-cols-2 gap-6 p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700 shadow-sm transition-all hover:shadow-md">
                                    <div className="flex items-center gap-4">
                                        <div
                                            className={`w-12 h-12 rounded-2xl flex items-center justify-center transition-all ${
                                                localSettings?.is_delivery_enabled
                                                    ? 'bg-emerald-100 text-emerald-600 dark:bg-emerald-950/30 dark:text-emerald-400'
                                                    : 'bg-gray-100 text-gray-400 dark:bg-gray-800 dark:text-gray-500'
                                            }`}
                                        >
                                            <Globe className="w-6 h-6" />
                                        </div>
                                        <div>
                                            <h3 className="font-black text-gray-900 dark:text-white">تفعيل خدمة التوصيل</h3>
                                            <p className="text-xs text-gray-500 dark:text-gray-400 font-medium">إتاحة خيار التوصيل وطلبات الدليفري في النظام</p>
                                        </div>
                                    </div>
                                    <div className="flex items-center justify-end gap-6">
                                        {localSettings?.is_delivery_enabled && (
                                            <div className="flex flex-col gap-1 items-end">
                                                <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest">
                                                    رسوم التوصيل الافتراضية
                                                </label>
                                                <input
                                                    type="number"
                                                    step="0.01"
                                                    value={
                                                        localSettings?.default_delivery_fee !== undefined &&
                                                        !isNaN(localSettings.default_delivery_fee)
                                                            ? localSettings.default_delivery_fee
                                                            : ''
                                                    }
                                                    onChange={(e) => {
                                                        const val = parseFloat(e.target.value);
                                                        handleChange('default_delivery_fee', isNaN(val) ? 0 : val);
                                                    }}
                                                    className="w-28 h-9 px-3 rounded-lg border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 focus:ring-2 focus:ring-indigo-500 outline-none transition-all font-bold text-sm text-left"
                                                />
                                            </div>
                                        )}
                                        <button
                                            type="button"
                                            onClick={() => handleChange('is_delivery_enabled', !localSettings?.is_delivery_enabled)}
                                            className={`relative inline-flex h-7 w-12 items-center rounded-full transition-colors focus:outline-none cursor-pointer ${
                                                localSettings?.is_delivery_enabled ? 'bg-indigo-600' : 'bg-gray-300 dark:bg-gray-700'
                                            }`}
                                        >
                                            <span
                                                className={`inline-block h-5 w-5 transform rounded-full bg-white transition-transform ${
                                                    localSettings?.is_delivery_enabled ? '-translate-x-6' : '-translate-x-1'
                                                }`}
                                            />
                                        </button>
                                    </div>
                                </div>

                                {/* Attendance & Deduction Policy Card (Admin Policy) */}
                                <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700 shadow-sm space-y-5">
                                    <div className="flex items-center gap-4">
                                        <div className="w-12 h-12 rounded-2xl bg-amber-100 text-amber-600 dark:bg-amber-950/30 dark:text-amber-400 flex items-center justify-center shrink-0">
                                            <Clock className="w-6 h-6" />
                                        </div>
                                        <div>
                                            <div className="flex items-center gap-2">
                                                <h3 className="font-black text-gray-900 dark:text-white">
                                                    سياسة مواعيد الحضور والانصراف والخصومات العامة
                                                </h3>
                                                <span className="text-[10px] bg-amber-100 dark:bg-amber-900/50 text-amber-700 dark:text-amber-300 font-bold px-2 py-0.5 rounded-full">
                                                    صلاحية الإدارة (Admin)
                                                </span>
                                            </div>
                                            <p className="text-xs text-gray-500 dark:text-gray-400 font-medium mt-0.5">
                                                تحديد موعد تسجيل حضور الموظفين بالبصمة، واحتساب قيمة الخصم المعتمدة عند التأخير، وتحديد قيمة الخصم في حالة الغياب.
                                            </p>
                                        </div>
                                    </div>

                                    <div className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 gap-4 pt-2">
                                        {/* Scheduled Start Time */}
                                        <div className="space-y-1.5">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                موعد الحضور الافتراضي
                                            </label>
                                            <input
                                                type="time"
                                                value={localSettings?.default_work_start_time || '09:00'}
                                                onChange={(e) => handleChange('default_work_start_time', e.target.value)}
                                                className="w-full px-3 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-bold text-sm text-gray-900 dark:text-white focus:ring-2 focus:ring-amber-500 outline-none"
                                            />
                                            <span className="text-[10px] text-gray-400 block">وقت بدء العمل المعتمد لحساب التأخير</span>
                                        </div>

                                        {/* Scheduled End Time */}
                                        <div className="space-y-1.5">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                موعد الانصراف الافتراضي
                                            </label>
                                            <input
                                                type="time"
                                                value={localSettings?.default_work_end_time || '17:00'}
                                                onChange={(e) => handleChange('default_work_end_time', e.target.value)}
                                                className="w-full px-3 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-bold text-sm text-gray-900 dark:text-white focus:ring-2 focus:ring-amber-500 outline-none"
                                            />
                                            <span className="text-[10px] text-gray-400 block">وقت نهاية الوردية الرسمية</span>
                                        </div>

                                        {/* Grace Period */}
                                        <div className="space-y-1.5">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                فترة السماح بالتأخير (دقائق)
                                            </label>
                                            <input
                                                type="number"
                                                min="0"
                                                max="120"
                                                value={localSettings?.default_late_grace_period_minutes ?? 15}
                                                onChange={(e) => handleChange('default_late_grace_period_minutes', parseInt(e.target.value) || 0)}
                                                className="w-full px-3 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-mono font-bold text-sm text-gray-900 dark:text-white focus:ring-2 focus:ring-amber-500 outline-none"
                                            />
                                            <span className="text-[10px] text-gray-400 block">دقائق مسموح بها قبل تسجيل التأخير (مثال: 15د)</span>
                                        </div>

                                        {/* Late Deduction Amount */}
                                        <div className="space-y-1.5">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                قيمة خصم التأخير المعتمدة (د.ل)
                                            </label>
                                            <input
                                                type="number"
                                                step="0.01"
                                                min="0"
                                                value={localSettings?.default_late_deduction_amount ?? 0}
                                                onChange={(e) => handleChange('default_late_deduction_amount', parseFloat(e.target.value) || 0)}
                                                className="w-full px-3 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-mono font-bold text-sm text-rose-600 dark:text-rose-400 focus:ring-2 focus:ring-rose-500 outline-none"
                                            />
                                            <span className="text-[10px] text-gray-400 block">قيمة الخصم عند البصمة بعد موعد الحضور والسماح</span>
                                        </div>

                                        {/* Absence Deduction Amount */}
                                        <div className="space-y-1.5 sm:col-span-2">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                قيمة خصم الغياب اليومي المعتمدة (د.ل)
                                            </label>
                                            <input
                                                type="number"
                                                step="0.01"
                                                min="0"
                                                value={localSettings?.default_absence_deduction_amount ?? 0}
                                                onChange={(e) => handleChange('default_absence_deduction_amount', parseFloat(e.target.value) || 0)}
                                                className="w-full px-3 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-mono font-bold text-sm text-rose-600 dark:text-rose-400 focus:ring-2 focus:ring-rose-500 outline-none"
                                            />
                                            <span className="text-[10px] text-gray-400 block">
                                                إذا كانت (0.00 د.ل) سيقوم النظام تلقائياً بخصم راتب اليوم الفعلي (الراتب ÷ 30). وإذا تم تحديد قيمة، سيتم تطبيقها كخصم ثابت لليوم.
                                            </span>
                                        </div>
                                    </div>
                                </div>

                                {/* Database & Server Section in Operational Tab (حصرية لـ SuperDev ظافر وأيوب) */}
                                {isSuperDev && (
                                    <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700 shadow-sm space-y-4">
                                        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                                            <div className="flex items-center gap-4">
                                                <div className="w-12 h-12 rounded-2xl bg-blue-100 text-blue-600 dark:bg-blue-950/30 dark:text-blue-400 flex items-center justify-center shrink-0">
                                                    <Database className="w-6 h-6" />
                                                </div>
                                                <div>
                                                    <div className="flex items-center gap-2 flex-wrap">
                                                        <h3 className="font-black text-gray-900 dark:text-white">
                                                            إدارة وقاعدة بيانات الخادم (PostgreSQL / SQLite)
                                                        </h3>
                                                        <span className="text-[11px] bg-blue-100 dark:bg-blue-900/50 text-blue-700 dark:text-blue-300 font-bold px-2 py-0.5 rounded-full">
                                                            SuperDev: ظافر & أيوب
                                                        </span>
                                                    </div>
                                                    <p className="text-xs text-gray-500 dark:text-gray-400 font-medium mt-0.5">
                                                        يدعم النظام التبديل التلقائي الذكي إلى PostgreSQL عند تثبيت السيرفر على جهاز العميل، أو العمل السلس على SQLite3.
                                                    </p>
                                                </div>
                                            </div>

                                            <button
                                                type="button"
                                                onClick={() => setShowPostgresGuideInOperational(!showPostgresGuideInOperational)}
                                                className="flex items-center gap-2 px-4 py-2.5 rounded-xl border border-blue-200 dark:border-blue-800/50 bg-blue-50/70 hover:bg-blue-100 dark:bg-blue-950/30 dark:hover:bg-blue-900/50 text-blue-700 dark:text-blue-300 font-bold text-xs transition cursor-pointer shrink-0"
                                            >
                                                <Database className="w-4 h-4" />
                                                <span>{showPostgresGuideInOperational ? 'إخفاء دليل إعداد PostgreSQL' : 'عرض خطوات تهيئة قاعدة بيانات PostgreSQL'}</span>
                                            </button>
                                        </div>

                                        {showPostgresGuideInOperational && (
                                            <div className="pt-4 border-t border-gray-100 dark:border-gray-700/60 animate-in fade-in">
                                                <SuperDevPostgresGuide developerName={superDevName} />
                                            </div>
                                        )}
                                    </div>
                                )}
                            </div>
                        )}

                        {/* Shortcuts Tab */}
                        {activeTab === 'shortcuts' && (
                            <div className="space-y-6 animate-in fade-in duration-500">
                                <SystemShortcutsGuide />
                            </div>
                        )}

                        {/* Updates Center Tab */}
                        {activeTab === 'updates' && (
                            <div className="space-y-6 animate-in fade-in duration-500">
                                <SystemUpdatesCenter />
                            </div>
                        )}
                    </div>

                    {/* SuperDev Tab */}
                    {!isDesktop && isSuperDev && activeTab === 'superdev' && (
                        <div className="space-y-6 animate-in fade-in duration-500">
                            {/* SuperDev Subtabs */}
                            <div className="flex items-center justify-center sm:justify-start gap-2 p-1.5 bg-gray-200/80 dark:bg-gray-800/80 rounded-2xl w-full sm:w-fit">
                                <button
                                    type="button"
                                    onClick={() => setSuperDevSubTab('database')}
                                    className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs sm:text-sm font-black transition-all cursor-pointer ${
                                        superDevSubTab === 'database'
                                            ? 'bg-blue-600 text-white shadow-sm'
                                            : 'text-gray-700 dark:text-gray-300 hover:bg-white/40 dark:hover:bg-gray-700/40'
                                    }`}
                                >
                                    <Database className="w-4 h-4" />
                                    <span>🗄️ تهيئة قاعدة بيانات PostgreSQL</span>
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setSuperDevSubTab('biometrics')}
                                    className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs sm:text-sm font-black transition-all cursor-pointer ${
                                        superDevSubTab === 'biometrics'
                                            ? 'bg-cyan-600 text-white shadow-sm'
                                            : 'text-gray-700 dark:text-gray-300 hover:bg-white/40 dark:hover:bg-gray-700/40'
                                    }`}
                                >
                                    <Network className="w-4 h-4" />
                                    <span>📡 أجهزة البصمة الشبكية</span>
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setSuperDevSubTab('keys')}
                                    className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs sm:text-sm font-black transition-all cursor-pointer ${
                                        superDevSubTab === 'keys'
                                            ? 'bg-amber-500 text-slate-950 shadow-sm'
                                            : 'text-gray-700 dark:text-gray-300 hover:bg-white/40 dark:hover:bg-gray-700/40'
                                    }`}
                                >
                                    <Key className="w-4 h-4" />
                                    <span>🔑 مولد مفاتيح الترخيص الفائق</span>
                                </button>
                            </div>

                            {/* Subtab Content */}
                            {superDevSubTab === 'database' && (
                                <SuperDevPostgresGuide developerName={superDevName} />
                            )}

                            {superDevSubTab === 'keys' && (
                                <SuperDevKeyGenerator
                                    currentMachineId={currentMachineId}
                                    developerName={superDevName}
                                />
                            )}

                            {superDevSubTab === 'biometrics' && (
                                <div className="p-6 bg-white dark:bg-gray-800 rounded-3xl border border-gray-100 dark:border-gray-700/60 shadow-sm space-y-6">
                                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-gray-100 dark:border-gray-700">
                                        <div className="flex items-center gap-3">
                                            <div className="w-12 h-12 rounded-2xl bg-cyan-100 dark:bg-cyan-950/40 text-cyan-600 dark:text-cyan-400 flex items-center justify-center shrink-0">
                                                <Network className="w-6 h-6" />
                                            </div>
                                            <div>
                                                <div className="flex items-center gap-2 flex-wrap">
                                                    <h3 className="font-black text-base text-gray-900 dark:text-white">
                                                        إعدادات أجهزة البصمة عبر كابل الإيثرنت (Cable EtherNet / LAN)
                                                    </h3>
                                                    <span className="text-[11px] bg-cyan-100 dark:bg-cyan-900/50 text-cyan-700 dark:text-cyan-300 font-bold px-2.5 py-0.5 rounded-full">
                                                        صلاحية SuperDev: ظافر & أيوب
                                                    </span>
                                                </div>
                                                <p className="text-xs text-gray-500 dark:text-gray-400 font-medium mt-0.5">
                                                    إدارة وضبط عنوان الـ IP والمنفذ المعتمد لجهاز البصمة الشبكي للربط مع شاشات الحضور وبصمات الموظفين.
                                                </p>
                                            </div>
                                        </div>
                                    </div>

                                    {/* Configuration Fields */}
                                    <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
                                        {/* IP Address */}
                                        <div className="space-y-2">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                عنوان IP لجهاز البصمة على الشبكة المحلية (Device Static IP)
                                            </label>
                                            <input
                                                type="text"
                                                value={localSettings?.biometric_device_ip || '192.168.1.201'}
                                                onChange={(e) => handleChange('biometric_device_ip', e.target.value)}
                                                placeholder="192.168.1.201"
                                                className="w-full px-4 py-2.5 rounded-xl border border-gray-200 dark:border-gray-700 bg-gray-50 dark:bg-gray-900 font-mono text-sm font-bold text-gray-900 dark:text-white focus:ring-2 focus:ring-cyan-500 outline-none"
                                                dir="ltr"
                                            />
                                            <p className="text-[11px] text-gray-400">
                                                العنوان الافتراضي الموصى به: <span className="font-mono font-bold text-cyan-600">192.168.1.201</span>
                                            </p>
                                        </div>

                                        {/* Port Selection */}
                                        <div className="space-y-2">
                                            <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                                منفذ الاتصال المعتمد (Communication Port)
                                            </label>
                                            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                                                {[
                                                    { port: 4370, label: '4370 (ZKTeco)', desc: 'المنفذ القياسي' },
                                                    { port: 4444, label: '4444 (Bridge)', desc: 'جسر الربط' },
                                                    { port: 8888, label: '8888 (Cloud)', desc: 'ADMS Push' },
                                                    { port: 5003, label: '5003 (طوارئ)', desc: 'منفذ احتياطي', backup: true },
                                                ].map(({ port, label, desc, backup }) => {
                                                    const active = (localSettings?.biometric_device_port || 4370) === port;
                                                    return (
                                                        <button
                                                            key={port}
                                                            type="button"
                                                            onClick={() => handleChange('biometric_device_port', port)}
                                                            className={`p-2.5 rounded-xl border text-center transition-all cursor-pointer ${
                                                                active
                                                                    ? backup
                                                                        ? 'bg-amber-600 text-white border-amber-600 shadow-sm'
                                                                        : 'bg-cyan-600 text-white border-cyan-600 shadow-sm'
                                                                    : 'bg-gray-50 dark:bg-gray-900 border-gray-200 dark:border-gray-700 text-gray-700 dark:text-gray-300 hover:border-cyan-500'
                                                            }`}
                                                        >
                                                            <div className="text-xs font-black font-mono">{label}</div>
                                                            <div className={`text-[9px] mt-0.5 ${active ? 'text-white/80' : 'text-gray-400'}`}>{desc}</div>
                                                        </button>
                                                    );
                                                })}
                                            </div>
                                        </div>
                                    </div>

                                    {/* Test Connection Box */}
                                    <div className="p-4 bg-gray-50 dark:bg-gray-900/60 rounded-2xl border border-gray-200 dark:border-gray-700/80 space-y-3">
                                        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                                            <div>
                                                <h4 className="text-xs font-black text-gray-800 dark:text-gray-200 flex items-center gap-2">
                                                    <Cable className="w-4 h-4 text-cyan-600" />
                                                    اختبار اتصال كابل الإيثرنت والتأكد من استجابة الجهاز فورياً
                                                </h4>
                                                <p className="text-[11px] text-gray-400 mt-0.5">
                                                    يقوم السيرفر بفحص العنوان والمنفذ المحدد وتجربة المنافذ البديلة والمكتبة البرمجية (pyzk).
                                                </p>
                                            </div>
                                            <button
                                                type="button"
                                                disabled={isTestingBiometric}
                                                onClick={handleTestBiometricConnection}
                                                className="px-4 py-2 bg-cyan-600 hover:bg-cyan-700 disabled:opacity-50 text-white text-xs font-black rounded-xl transition-all flex items-center justify-center gap-2 cursor-pointer shrink-0 shadow-sm"
                                            >
                                                <Cable className={`w-3.5 h-3.5 ${isTestingBiometric ? 'animate-spin' : ''}`} />
                                                <span>{isTestingBiometric ? 'جاري الفحص المباشر...' : 'فحص الاتصال بالجهاز (Test Connection)'}</span>
                                            </button>
                                        </div>

                                        {biometricTestResult.status !== 'idle' && (
                                            <div className={`p-3.5 rounded-xl text-xs font-bold transition-all ${
                                                biometricTestResult.status === 'online'
                                                    ? 'bg-emerald-50 dark:bg-emerald-950/40 text-emerald-800 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800/50'
                                                    : 'bg-rose-50 dark:bg-rose-950/40 text-rose-800 dark:text-rose-300 border border-rose-200 dark:border-rose-800/50'
                                            }`}>
                                                <div className="flex items-start gap-2.5">
                                                    {biometricTestResult.status === 'online' ? (
                                                        <CheckCircle2 className="w-4 h-4 text-emerald-600 dark:text-emerald-400 shrink-0 mt-0.5" />
                                                    ) : (
                                                        <AlertCircle className="w-4 h-4 text-rose-600 dark:text-rose-400 shrink-0 mt-0.5" />
                                                    )}
                                                    <div className="space-y-1">
                                                        <p className="font-black">{biometricTestResult.message}</p>
                                                        {biometricTestResult.deviceInfo && (
                                                            <div className="text-[11px] font-mono opacity-90 grid grid-cols-2 gap-2 mt-2 pt-2 border-t border-emerald-200 dark:border-emerald-800/50">
                                                                <div>الجهاز: {biometricTestResult.deviceInfo.device_name || 'ZKTeco Terminal'}</div>
                                                                <div>الفيرموير: {biometricTestResult.deviceInfo.firmware || 'معياري'}</div>
                                                                <div>الرقم التسلسلي: {biometricTestResult.deviceInfo.serial_number || 'N/A'}</div>
                                                                <div>المنفذ النشط: {biometricTestResult.openPorts?.join(', ') || localSettings?.biometric_device_port || 4370}</div>
                                                            </div>
                                                        )}
                                                    </div>
                                                </div>
                                            </div>
                                        )}
                                    </div>

                                    {/* SuperDev Quick Save Action */}
                                    <div className="flex items-center justify-end pt-3 border-t border-gray-100 dark:border-gray-700">
                                        <button
                                            type="button"
                                            disabled={saving}
                                            onClick={handleSave}
                                            className="flex items-center gap-2 px-6 py-2.5 bg-cyan-600 hover:bg-cyan-700 disabled:opacity-50 text-white text-xs font-black rounded-xl transition-all shadow-md cursor-pointer"
                                        >
                                            <Save className="w-4 h-4" />
                                            <span>{saving ? 'جاري حفظ الإعدادات...' : 'حفظ إعدادات جهاز البصمة'}</span>
                                        </button>
                                    </div>
                                </div>
                            )}
                        </div>
                    )}
                </div>

                {/* نافذة اعتماد جهاز المطور السري (SuperDev Device Authorization Modal) */}
                {!isDesktop && showPairingModal && (
                    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4">
                        <div className="bg-slate-900 border-2 border-amber-500/70 rounded-3xl p-6 sm:p-8 max-w-md w-full text-white shadow-2xl relative animate-in fade-in zoom-in-95">
                            <div className="flex items-center gap-3 mb-4">
                                <div className="p-3 bg-amber-500 text-slate-950 rounded-2xl font-black shadow-lg">
                                    <Key className="w-6 h-6" />
                                </div>
                                <div>
                                    <h3 className="text-lg font-black text-white">اعتماد جهاز المطور (SuperDev)</h3>
                                    <p className="text-xs text-slate-400">خاص بـ ظافر وأيوب لاعتماد جهاز جديد</p>
                                </div>
                            </div>

                            {pairError && (
                                <div className="mb-4 p-3 bg-rose-500/20 border border-rose-500/40 rounded-xl text-rose-300 text-xs font-bold">
                                    {pairError}
                                </div>
                            )}

                            {pairSuccess && (
                                <div className="mb-4 p-3 bg-emerald-500/20 border border-emerald-500/40 rounded-xl text-emerald-300 text-xs font-bold">
                                    {pairSuccess}
                                </div>
                            )}

                            <form onSubmit={handleAuthorizeDeviceSubmit} className="space-y-4">
                                <div>
                                    <label className="text-xs font-bold text-slate-300 block mb-1">
                                        الرمز السري الفائق للمطور (Master Passcode)
                                    </label>
                                    <input
                                        type="password"
                                        value={pairPasscode}
                                        onChange={(e) => setPairPasscode(e.target.value)}
                                        placeholder="أدخل الرمز السري..."
                                        className="w-full px-4 py-2.5 bg-slate-950 border border-slate-700 rounded-xl text-amber-300 font-mono text-sm focus:outline-none focus:border-amber-400"
                                        autoFocus
                                        required
                                    />
                                    <span className="text-[10px] text-slate-500 mt-1 block">
                                        معرّف هذا الجهاز: {currentMachineId || 'جاري التعرف...'}
                                    </span>
                                </div>

                                <div className="flex items-center justify-end gap-2 pt-2">
                                    <button
                                        type="button"
                                        onClick={() => { setShowPairingModal(false); setPairError(null); }}
                                        className="px-4 py-2 bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-bold rounded-xl cursor-pointer"
                                    >
                                        إلغاء
                                    </button>
                                    <button
                                        type="submit"
                                        disabled={pairLoading}
                                        className="px-5 py-2 bg-amber-500 hover:bg-amber-400 text-slate-950 text-xs font-black rounded-xl shadow-md disabled:opacity-50 cursor-pointer"
                                    >
                                        {pairLoading ? 'جاري الاعتماد...' : 'اعتماد هذا الجهاز'}
                                    </button>
                                </div>
                            </form>
                        </div>
                    </div>
                )}
            </main>
        </div>
    );
}

