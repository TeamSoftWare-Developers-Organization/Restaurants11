'use client';

import React, { useEffect, useState } from 'react';
import { Sidebar, Modal, StaffRosteringView } from '@/components';
import {
    Users,
    Plus,
    Search,
    Filter,
    Pencil,
    Trash2,
    Save,
    UserCircle,
    Phone,
    Briefcase,
    Shield,
    ShieldCheck,
    Check,
    X,
    Lock,
    Key,
    RotateCcw,
    Fingerprint,
    Upload,
    CheckCircle2,
    AlertCircle,
    Sparkles,
    Smartphone,
    Network,
    Cable,
    Clock
} from 'lucide-react';
import { useAuthStore } from '@/store/authStore';
import { useUIStore } from '@/store/uiStore';
import { useSettingsStore } from '@/store/settingsStore';
import { useRouter } from 'next/navigation';
import { employeeService, Employee, AVAILABLE_PERMISSIONS, UserPermissions } from '@/services/employeeService';
import { attendanceService } from '@/services/attendanceService';
import { confirmDialog, alertDialog } from '@/store/modalStore';
import { enrollSmartphoneBiometrics, captureEthernetTerminalFingerprint, DEFAULT_ETHERNET_IP, DEFAULT_ETHERNET_PORT, BACKUP_ETHERNET_PORT, ETHERNET_PORTS } from '@/lib/biometrics';

export default function EmployeesPage() {
    const { isSidebarCollapsed } = useUIStore();
    const { isLoggedIn } = useAuthStore();
    const router = useRouter();
    const { settings, fetchSettings } = useSettingsStore();
    const [isClient, setIsClient] = useState(false);
    const [employeesData, setEmployeesData] = useState<Employee[]>([]);
    const [isLoading, setIsLoading] = useState(true);
    const [searchQuery, setSearchQuery] = useState('');

    // Active Tab: 'list' for employee cards/table, 'permissions' for permission matrix, 'rostering' for AI predictive schedule
    const [activeTab, setActiveTab] = useState<'list' | 'permissions' | 'rostering'>('list');

    // Employee Form Modal
    const [isModalOpen, setIsModalOpen] = useState(false);
    const [editingItem, setEditingItem] = useState<Employee | null>(null);
    const [formData, setFormData] = useState<any>({
        first_name: '',
        last_name: '',
        role: 'waiter',
        phone_number: '',
        basic_salary: 0,
        username: '',
        password: '',
        work_start_time: '09:00',
        work_end_time: '17:00',
        late_grace_period_minutes: 15,
        late_deduction_amount: 0,
        absence_deduction_amount: 0
    });

    // Permission Edit Modal
    const [isPermModalOpen, setIsPermModalOpen] = useState(false);
    const [selectedEmployeeForPerms, setSelectedEmployeeForPerms] = useState<Employee | null>(null);
    const [tempPermissions, setTempPermissions] = useState<UserPermissions>({});
    const [isSavingPerms, setIsSavingPerms] = useState(false);

    // Fingerprint / Biometric Enrollment Modal
    const [selectedEmpForFingerprint, setSelectedEmpForFingerprint] = useState<Employee | null>(null);
    const [isFingerprintModalOpen, setIsFingerprintModalOpen] = useState(false);
    const [isEnrollingFingerprint, setIsEnrollingFingerprint] = useState(false);
    const [enrollMsg, setEnrollMsg] = useState<{ type: 'success' | 'error'; text: string } | null>(null);
    const [activeBiometricTab, setActiveBiometricTab] = useState<'smartphone' | 'ethernet_terminal'>('ethernet_terminal');
    const [hardwareScanStep, setHardwareScanStep] = useState<'idle' | 'ready' | 'touch' | 'captured'>('idle');
    const [terminalEmployeeId, setTerminalEmployeeId] = useState('');


    useEffect(() => {
        setIsClient(true);
        if (!isLoggedIn) {
            router.push('/login');
        } else {
            fetchEmployees();
        if (!settings) fetchSettings();
        }
    }, [isLoggedIn, router]);

    const fetchEmployees = async () => {
        try {
            setIsLoading(true);
            const data = await employeeService.getEmployees();
            setEmployeesData(data);
        } catch (err) {
            console.error('Fetch employees failed', err);
        } finally {
            setIsLoading(false);
        }
    };

    const handleOpenModal = (item?: Employee) => {
        if (item) {
            setEditingItem(item);
            const cleanPhone = item.phone_number && !item.phone_number.includes('@') ? item.phone_number : '';
            setFormData({
                first_name: item.first_name,
                last_name: item.last_name,
                role: item.role,
                phone_number: cleanPhone,
                basic_salary: item.basic_salary || 0,
                username: item.username,
                password: '', // Don't show password
                work_start_time: item.work_start_time || '09:00',
                work_end_time: item.work_end_time || '17:00',
                late_grace_period_minutes: item.late_grace_period_minutes !== undefined ? item.late_grace_period_minutes : 15,
                late_deduction_amount: item.late_deduction_amount || 0,
                absence_deduction_amount: item.absence_deduction_amount || 0
            });
        } else {
            setEditingItem(null);
            setFormData({
                first_name: '',
                last_name: '',
                role: 'waiter',
                phone_number: '',
                basic_salary: 0,
                username: '',
                password: '',
                work_start_time: '09:00',
                work_end_time: '17:00',
                late_grace_period_minutes: 15,
                late_deduction_amount: 0,
                absence_deduction_amount: 0
            });
        }
        setIsModalOpen(true);
    };

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        try {
            if (editingItem) {
                // If password is empty, don't update it
                const updateData = { ...formData };
                if (!updateData.password) delete updateData.password;
                await employeeService.updateEmployee(editingItem.id, updateData);
            } else {
                await employeeService.createEmployee(formData);
            }
            setIsModalOpen(false);
            fetchEmployees();
        if (!settings) fetchSettings();
        } catch (err) {
            console.error('Save failed', err);
        }
    };

    const handleDelete = async (id: number) => {
        const confirmed = await confirmDialog({
            title: 'حذف الموظف',
            message: 'هل أنت متأكد من حذف هذا الموظف؟ لا يمكن التراجع عن هذا الإجراء.',
            confirmText: 'نعم، حذف الموظف',
            cancelText: 'إلغاء',
            variant: 'danger',
        });
        if (confirmed) {
            try {
                await employeeService.deleteEmployee(id);
                fetchEmployees();
        if (!settings) fetchSettings();
            } catch (err) {
                console.error('Delete failed', err);
                await alertDialog({
                    title: 'خطأ في الحذف',
                    message: 'حدث خطأ أثناء محاولة حذف الموظف، يرجى المحاولة مرة أخرى.',
                    variant: 'error',
                });
            }
        }
    };

    // Open Permissions Modal for an employee
    const handleOpenPermissionsModal = (emp: Employee) => {
        setSelectedEmployeeForPerms(emp);
        setTempPermissions({ ...(emp.permissions || {}) });
        setIsPermModalOpen(true);
    };

    // Toggle specific permission
    const handleTogglePermission = (key: string) => {
        setTempPermissions(prev => ({
            ...prev,
            [key]: !prev[key]
        }));
    };

    // Select all or deselect all
    const handleSetAllPermissions = (enable: boolean) => {
        const updated: UserPermissions = {};
        AVAILABLE_PERMISSIONS.forEach(p => {
            updated[p.key] = enable;
        });
        setTempPermissions(updated);
    };

    // Save updated permissions
    const handleSavePermissions = async () => {
        if (!selectedEmployeeForPerms) return;
        try {
            setIsSavingPerms(true);
            await employeeService.updateEmployeePermissions(selectedEmployeeForPerms.id, tempPermissions);
            setIsPermModalOpen(false);
            fetchEmployees();
        if (!settings) fetchSettings();
        } catch (err) {
            console.error('Failed to update permissions', err);
            await alertDialog({
                title: 'خطأ في الحفظ',
                message: 'حدث خطأ أثناء حفظ الصلاحيات',
                variant: 'error',
            });
        } finally {
            setIsSavingPerms(false);
        }
    };

    // Fingerprint / Biometric Modal Handlers
    const handleOpenFingerprintModal = (emp: Employee) => {
        setSelectedEmpForFingerprint(emp);
        setEnrollMsg(null);
        setActiveBiometricTab('ethernet_terminal');
        setHardwareScanStep('idle');
        setTerminalEmployeeId('');
                setIsFingerprintModalOpen(true);
    };

    const handleSmartphoneEnroll = async () => {
        if (!selectedEmpForFingerprint) return;
        try {
            setIsEnrollingFingerprint(true);
            setEnrollMsg(null);
            const fullName = `${selectedEmpForFingerprint.first_name || ''} ${selectedEmpForFingerprint.last_name || ''}`.trim() || selectedEmpForFingerprint.username;
            const result = await enrollSmartphoneBiometrics(selectedEmpForFingerprint.id, fullName);
            const res = await attendanceService.enrollBiometric(selectedEmpForFingerprint.id, result);
            setEnrollMsg({ type: 'success', text: res.message || 'تم تسجيل بصمة الهاتف والمستشعر الذكي بنجاح!' });
            fetchEmployees();
        if (!settings) fetchSettings();
        } catch (err: any) {
            console.error('Smartphone enrollment error:', err);
            const errDetail = err.response?.data?.detail || err.response?.data?.message || err.message || 'فشل مسح بصمة الهاتف أو تم إلغاؤها.';
            setEnrollMsg({ type: 'error', text: errDetail });
        } finally {
            setIsEnrollingFingerprint(false);
        }
    };

    const handleEthernetEnroll = async () => {
        if (!selectedEmpForFingerprint) return;
        try {
            setIsEnrollingFingerprint(true);
            setHardwareScanStep('ready');
            setEnrollMsg(null);

            await new Promise(r => setTimeout(r, 400));
            setHardwareScanStep('touch');

            const fullName = `${selectedEmpForFingerprint.first_name || ''} ${selectedEmpForFingerprint.last_name || ''}`.trim() || selectedEmpForFingerprint.username;
            const ip = settings?.biometric_device_ip || DEFAULT_ETHERNET_IP;
            const port = settings?.biometric_device_port || DEFAULT_ETHERNET_PORT;
            const result = await captureEthernetTerminalFingerprint(
                selectedEmpForFingerprint.id,
                fullName,
                ip,
                port,
                terminalEmployeeId
            );

            await new Promise(r => setTimeout(r, 600));
            setHardwareScanStep('captured');

            const res = await attendanceService.enrollBiometric(selectedEmpForFingerprint.id, result);
            setEnrollMsg({ type: 'success', text: res.message || 'تم ربط واعتماد بصمة الموظف عبر كابل الإيثرنت (Cable EtherNet) بنجاح!' });
            fetchEmployees();
        if (!settings) fetchSettings();
        } catch (err: any) {
            console.error('Ethernet enrollment error:', err);
            setEnrollMsg({ type: 'error', text: err.message || 'فشل ربط البصمة بجهاز كابل الإيثرنت.' });
            setHardwareScanStep('idle');
        } finally {
            setIsEnrollingFingerprint(false);
        }
    };

    const handleTerminalEnroll = async () => {
        if (!selectedEmpForFingerprint || !terminalEmployeeId.trim()) return;
        try {
            setIsEnrollingFingerprint(true);
            setEnrollMsg(null);
            const res = await attendanceService.enrollBiometric(selectedEmpForFingerprint.id, {
                biometric_type: 'zkteco_terminal',
                credential_id: `TERM-USER-${terminalEmployeeId.trim()}`,
                device_info: `ZKTeco Attendance Terminal (User ID: ${terminalEmployeeId.trim()})`,
                template_data: { terminalUserId: terminalEmployeeId.trim() }
            });
            setEnrollMsg({ type: 'success', text: res.message || 'تم ربط معرّف الموظف بجهاز الحضور بنجاح!' });
            fetchEmployees();
        if (!settings) fetchSettings();
        } catch (err: any) {
            setEnrollMsg({ type: 'error', text: err.response?.data?.detail || err.message || 'فشل ربط جهاز البصمة.' });
        } finally {
            setIsEnrollingFingerprint(false);
        }
    };

    const filteredEmployees = employeesData.filter(emp =>
        emp.first_name?.toLowerCase().includes(searchQuery.toLowerCase()) ||
        emp.last_name?.toLowerCase().includes(searchQuery.toLowerCase()) ||
        emp.username?.toLowerCase().includes(searchQuery.toLowerCase()) ||
        emp.phone_number?.includes(searchQuery)
    );

    const getRoleName = (role: string) => {
        switch (role) {
            case 'manager': return 'مدير النظام';
            case 'cashier': return 'كاشير';
            case 'waiter': return 'نادل';
            case 'chef': return 'طاهٍ';
            default: return role;
        }
    };

    const getRoleBadgeStyle = (role: string) => {
        switch (role) {
            case 'manager': return 'bg-purple-50 text-purple-700 dark:bg-purple-950/40 dark:text-purple-300 border-purple-200 dark:border-purple-800/40';
            case 'cashier': return 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/40 dark:text-emerald-300 border-emerald-200 dark:border-emerald-800/40';
            case 'waiter': return 'bg-blue-50 text-blue-700 dark:bg-blue-950/40 dark:text-blue-300 border-blue-200 dark:border-blue-800/40';
            case 'chef': return 'bg-amber-50 text-amber-700 dark:bg-amber-950/40 dark:text-amber-300 border-amber-200 dark:border-amber-800/40';
            default: return 'bg-gray-50 text-gray-700 dark:bg-gray-800 dark:text-gray-300 border-gray-200 dark:border-gray-700';
        }
    };

    if (!isClient || !isLoggedIn) return null;

    return (
        <div className="flex flex-col lg:flex-row bg-background dark:bg-background min-h-screen transition-colors duration-300 overflow-x-hidden min-w-0 w-full" dir="rtl">
            <Sidebar />

            <main className={`flex-1 min-w-0 w-full mr-0 ${isSidebarCollapsed ? 'lg:mr-20' : 'lg:mr-64'} min-h-screen p-3.5 sm:p-6 lg:p-8 transition-all duration-300 overflow-x-hidden`}>
                {/* Header */}
                <header className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 mb-6">
                    <div className="flex items-center gap-3.5 sm:gap-4">
                        <div className="w-10 sm:w-12 h-10 sm:h-12 bg-blue-600/10 dark:bg-blue-600/20 text-blue-600 dark:text-blue-400 rounded-2xl flex items-center justify-center shadow-lg shadow-blue-600/10 border border-blue-500/20 shrink-0">
                            <Users className="w-5 sm:w-6 h-5 sm:h-6" />
                        </div>
                        <div>
                            <h1 className="text-xl sm:text-2xl md:text-3xl font-black text-gray-900 dark:text-white leading-none mb-1">
                                إدارة المستخدمين والصلاحيات
                            </h1>
                            <p className="text-gray-400 dark:text-gray-500 text-xs sm:text-sm font-bold opacity-80">
                                تعيين حسابات فريق العمل وتحديد صلاحيات الوصول لكل شاشة في النظام
                            </p>
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2 w-full sm:w-auto">
                        {/* Tab Switcher */}
                        <div className="bg-gray-100 dark:bg-gray-800/60 p-1 rounded-xl flex items-center gap-1 border border-gray-200/50 dark:border-gray-700/40 flex-1 sm:flex-none">
                            <button
                                type="button"
                                onClick={() => setActiveTab('list')}
                                className={`flex-1 sm:flex-none px-3 py-1.5 rounded-lg text-xs font-black transition-all flex items-center justify-center gap-1.5 cursor-pointer ${
                                    activeTab === 'list'
                                        ? 'bg-white dark:bg-gray-900 text-blue-600 dark:text-blue-400 shadow-xs'
                                        : 'text-gray-500 hover:text-gray-900 dark:hover:text-white'
                                }`}
                            >
                                <Users className="w-3.5 h-3.5" />
                                <span>قائمة المستخدمين</span>
                            </button>
                            <button
                                type="button"
                                onClick={() => setActiveTab('permissions')}
                                className={`flex-1 sm:flex-none px-3 py-1.5 rounded-lg text-xs font-black transition-all flex items-center justify-center gap-1.5 cursor-pointer ${
                                    activeTab === 'permissions'
                                        ? 'bg-white dark:bg-gray-900 text-blue-600 dark:text-blue-400 shadow-xs'
                                        : 'text-gray-500 hover:text-gray-900 dark:hover:text-white'
                                }`}
                            >
                                <Shield className="w-3.5 h-3.5" />
                                <span>مصفوفة الصلاحيات</span>
                            </button>
                            <button
                                type="button"
                                onClick={() => setActiveTab('rostering')}
                                className={`flex-1 sm:flex-none px-3 py-1.5 rounded-lg text-xs font-black transition-all flex items-center justify-center gap-1.5 cursor-pointer ${
                                    activeTab === 'rostering'
                                        ? 'bg-gradient-to-r from-purple-600 to-indigo-600 text-white shadow-sm shadow-purple-600/20'
                                        : 'text-gray-500 hover:text-purple-600 dark:hover:text-purple-400'
                                }`}
                            >
                                <Sparkles className="w-3.5 h-3.5" />
                                <span>الجدولة الذكية للورديات</span>
                            </button>
                        </div>

                        <button
                            onClick={() => handleOpenModal()}
                            className="flex-1 sm:flex-none group flex items-center justify-center gap-2 bg-blue-600 hover:bg-blue-700 text-white px-4 py-2.5 rounded-xl shadow-lg shadow-blue-600/15 active:scale-95 transition-all font-black text-xs cursor-pointer"
                        >
                            <Plus className="w-4 h-4" />
                            مستخدم جديد
                        </button>
                    </div>
                </header>

                {/* Tab 1: Employee List */}
                {activeTab === 'list' && (
                    <section className="bg-card dark:bg-card rounded-2xl shadow-sm border border-gray-100 dark:border-gray-800/40 overflow-hidden">
                        <div className="p-4 md:p-6 border-b border-gray-50 dark:border-gray-800/30 flex flex-col md:flex-row items-center justify-between gap-4">
                            <div className="relative w-full md:w-80 group">
                                <Search className="absolute right-3.5 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400 group-focus-within:text-blue-600 transition-colors" />
                                <input
                                    type="text"
                                    value={searchQuery}
                                    onChange={(e) => setSearchQuery(e.target.value)}
                                    placeholder="بحث بالاسم أو اسم المستخدم..."
                                    className="w-full h-10 bg-gray-50/50 dark:bg-gray-900/40 border border-gray-100/50 dark:border-gray-800 focus:bg-white dark:focus:bg-gray-900 focus:ring-2 focus:ring-blue-600/10 rounded-xl pr-10 pl-4 text-xs font-bold transition-all outline-none"
                                />
                            </div>

                            <span className="text-xs font-bold text-gray-400">
                                إجمالي المستخدمين: <span className="font-black text-gray-700 dark:text-gray-200">{filteredEmployees.length}</span>
                            </span>
                        </div>

                        <div className="overflow-x-auto text-sm scrollbar-thin">
                            <table className="w-full min-w-[1020px] text-right" dir="rtl">
                                <thead>
                                    <tr className="bg-gray-50/70 dark:bg-gray-900/40 border-b border-gray-100 dark:border-gray-800/50">
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap">المستخدم</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap">الدور الوظيفي</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap">مواعيد الدوام والجزاءات</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap text-center">الهاتف</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap text-center">الصلاحيات الممنوحة</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap text-center">بصمة الإصبع</th>
                                        <th className="px-4 py-3.5 text-gray-500 dark:text-gray-400 font-black text-[11px] uppercase tracking-wider whitespace-nowrap text-center">الإجراءات</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-gray-100/80 dark:divide-gray-800/40">
                                    {isLoading ? (
                                        <tr><td colSpan={7} className="p-8 text-center text-gray-400 font-bold italic">جاري التحميل...</td></tr>
                                    ) : filteredEmployees.length === 0 ? (
                                        <tr><td colSpan={7} className="p-8 text-center text-gray-400 font-bold">لا يوجد مستخدمون مطابقون.</td></tr>
                                    ) : filteredEmployees.map((employee) => {
                                        const grantedCount = employee.role === 'manager'
                                            ? AVAILABLE_PERMISSIONS.length
                                            : Object.values(employee.permissions || {}).filter(Boolean).length;
                                        const displayUsername = employee.username?.includes('@')
                                            ? employee.username
                                            : `@${employee.username}`;
                                        const initials = `${(employee.first_name || '?')[0] || ''}${(employee.last_name || '')[0] || ''}`.trim().toUpperCase() || 'U';

                                        return (
                                            <tr key={employee.id} className="hover:bg-blue-50/30 dark:hover:bg-gray-900/30 transition-colors group">
                                                <td className="px-4 py-3.5 whitespace-nowrap">
                                                    <div className="flex items-center gap-3">
                                                        <div className="w-9 h-9 rounded-xl bg-gradient-to-br from-blue-50 to-indigo-100 dark:from-blue-950/60 dark:to-indigo-900/40 border border-blue-200/60 dark:border-indigo-800/40 flex items-center justify-center text-xs font-black text-indigo-700 dark:text-indigo-300 shrink-0 shadow-2xs">
                                                            {initials}
                                                        </div>
                                                        <div className="min-w-0">
                                                            <div className="font-black text-sm text-gray-900 dark:text-gray-100 leading-tight truncate max-w-[180px]">
                                                                {employee.first_name} {employee.last_name}
                                                            </div>
                                                            <div className="text-[11px] text-gray-400 dark:text-gray-500 font-semibold mt-0.5 truncate max-w-[180px] text-right">
                                                                <span dir="ltr" className="inline-block">{displayUsername}</span>
                                                            </div>
                                                        </div>
                                                    </div>
                                                </td>
                                                <td className="px-4 py-3.5 whitespace-nowrap">
                                                    <span className={`inline-flex items-center px-2.5 py-1 rounded-lg text-[11px] font-black border whitespace-nowrap ${getRoleBadgeStyle(employee.role)}`}>
                                                        {getRoleName(employee.role)}
                                                    </span>
                                                </td>
                                                <td className="px-4 py-3.5">
                                                    <div className="flex flex-col gap-1.5 min-w-[260px]">
                                                        <div className="flex items-center gap-2">
                                                            <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-gray-100/90 dark:bg-gray-800/70 text-gray-800 dark:text-gray-200 font-mono text-[11px] font-bold border border-gray-200/60 dark:border-gray-700/50 whitespace-nowrap" dir="ltr">
                                                                <Clock className="w-3 h-3 text-amber-500 shrink-0" />
                                                                <span>{employee.work_start_time || '09:00'} - {employee.work_end_time || '17:00'}</span>
                                                            </span>
                                                            <span className="px-2 py-0.5 rounded-md bg-amber-50 dark:bg-amber-950/30 text-amber-700 dark:text-amber-400 border border-amber-200/50 dark:border-amber-800/30 text-[10px] font-bold whitespace-nowrap">
                                                                سماح {employee.late_grace_period_minutes ?? 15} د · تأخير {Number(employee.late_deduction_amount || 0).toLocaleString('ar-LY')} د.ل
                                                            </span>
                                                        </div>
                                                        <div className="flex items-center">
                                                            <span className="inline-flex items-center px-2 py-0.5 rounded-md bg-rose-50/80 dark:bg-rose-950/30 text-rose-600 dark:text-rose-400 border border-rose-200/50 dark:border-rose-800/30 text-[10px] font-bold whitespace-nowrap">
                                                                خصم غياب: {Number(employee.absence_deduction_amount || 0) > 0 ? `${Number(employee.absence_deduction_amount).toLocaleString('ar-LY')} د.ل` : 'راتب اليوم تلقائياً'}
                                                            </span>
                                                        </div>
                                                    </div>
                                                </td>
                                                <td className="px-4 py-3.5 text-center whitespace-nowrap">
                                                    {employee.phone_number ? (
                                                        <span className="font-bold text-gray-700 dark:text-gray-300 tabular-nums text-xs" dir="ltr">
                                                            {employee.phone_number}
                                                        </span>
                                                    ) : (
                                                        <span className="text-gray-300 dark:text-gray-600 font-bold text-xs">—</span>
                                                    )}
                                                </td>
                                                <td className="px-4 py-3.5 text-center whitespace-nowrap">
                                                    <button
                                                        type="button"
                                                        onClick={() => handleOpenPermissionsModal(employee)}
                                                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[11px] font-black bg-indigo-50/90 dark:bg-indigo-950/30 text-indigo-700 dark:text-indigo-300 border border-indigo-200/60 dark:border-indigo-800/40 hover:bg-indigo-100/80 dark:hover:bg-indigo-900/40 transition-all whitespace-nowrap cursor-pointer"
                                                    >
                                                        <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                                                        <span>{grantedCount} من {AVAILABLE_PERMISSIONS.length} أقسام</span>
                                                    </button>
                                                </td>
                                                <td className="px-4 py-3.5 text-center whitespace-nowrap">
                                                    <button
                                                        type="button"
                                                        onClick={() => handleOpenFingerprintModal(employee)}
                                                        className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[11px] font-black border transition-all whitespace-nowrap cursor-pointer ${
                                                            employee.has_fingerprint
                                                                ? 'bg-emerald-50 dark:bg-emerald-950/30 text-emerald-700 dark:text-emerald-300 border-emerald-200/60 dark:border-emerald-800/40 hover:bg-emerald-100/70'
                                                                : 'bg-amber-50 dark:bg-amber-950/30 text-amber-700 dark:text-amber-300 border-amber-200/60 dark:border-amber-800/40 hover:bg-amber-100/70'
                                                        }`}
                                                    >
                                                        <Fingerprint className="w-3.5 h-3.5 shrink-0" />
                                                        <span>{employee.has_fingerprint ? 'بصمة مسجلة' : 'تسجيل بصمة'}</span>
                                                    </button>
                                                </td>
                                                <td className="px-4 py-3.5 whitespace-nowrap">
                                                    <div className="flex justify-center items-center gap-1.5">
                                                        <button
                                                            onClick={() => handleOpenFingerprintModal(employee)}
                                                            title={employee.has_fingerprint ? "تحديث البصمة" : "تسجيل بصمة"}
                                                            className="w-8 h-8 flex items-center justify-center bg-purple-50/70 dark:bg-purple-950/20 text-purple-600 dark:text-purple-400 rounded-xl hover:bg-purple-100 dark:hover:bg-purple-900/40 hover:scale-105 transition-all border border-purple-200/60 dark:border-purple-900/30 cursor-pointer"
                                                        >
                                                            <Fingerprint className="w-4 h-4" />
                                                        </button>
                                                        <button
                                                            onClick={() => handleOpenPermissionsModal(employee)}
                                                            title="تعديل الصلاحيات"
                                                            className="w-8 h-8 flex items-center justify-center bg-indigo-50/70 dark:bg-indigo-950/20 text-indigo-600 dark:text-indigo-400 rounded-xl hover:bg-indigo-100 dark:hover:bg-indigo-900/40 hover:scale-105 transition-all border border-indigo-200/60 dark:border-indigo-900/30 cursor-pointer"
                                                        >
                                                            <Key className="w-4 h-4" />
                                                        </button>
                                                        <button
                                                            onClick={() => handleOpenModal(employee)}
                                                            title="تعديل البيانات"
                                                            className="w-8 h-8 flex items-center justify-center bg-blue-50/70 dark:bg-blue-950/20 text-blue-600 dark:text-blue-400 rounded-xl hover:bg-blue-100 dark:hover:bg-blue-900/40 hover:scale-105 transition-all border border-blue-200/60 dark:border-blue-900/30 cursor-pointer"
                                                        >
                                                            <Pencil className="w-4 h-4" />
                                                        </button>
                                                        <button
                                                            onClick={() => handleDelete(employee.id)}
                                                            title="حذف"
                                                            className="w-8 h-8 flex items-center justify-center bg-rose-50/70 dark:bg-rose-950/20 text-rose-600 dark:text-rose-400 rounded-xl hover:bg-rose-100 dark:hover:bg-rose-900/40 hover:scale-105 transition-all border border-rose-200/60 dark:border-rose-900/30 cursor-pointer"
                                                        >
                                                            <Trash2 className="w-4 h-4" />
                                                        </button>
                                                    </div>
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    </section>
                )}

                {/* Tab 2: Interactive Permissions Matrix */}
                {activeTab === 'permissions' && (
                    <section className="space-y-4">
                        <div className="bg-card dark:bg-card p-5 rounded-2xl border border-gray-100 dark:border-gray-800/40 shadow-sm flex flex-col md:flex-row md:items-center justify-between gap-4">
                            <div>
                                <h3 className="text-sm font-black text-gray-900 dark:text-white flex items-center gap-2">
                                    <Shield className="w-4 h-4 text-blue-600" />
                                    مصفوفة الصلاحيات الشاملة
                                </h3>
                                <p className="text-[11px] text-gray-400 font-bold mt-0.5">
                                    نظرة عامة على الشاشات والوظائف المتاحة لكل موظف، مع إمكانية تعديل صلاحيات أي موظف فوراً.
                                </p>
                            </div>
                        </div>

                        <div className="bg-card dark:bg-card rounded-2xl shadow-sm border border-gray-100 dark:border-gray-800/40 overflow-x-auto w-full max-w-full scrollbar-thin">
                            <table className="w-full text-right text-xs" dir="rtl">
                                <thead>
                                    <tr className="bg-gray-50/50 dark:bg-gray-900/30 border-b border-gray-100 dark:border-gray-800">
                                        <th className="p-3.5 font-black text-gray-700 dark:text-gray-300 min-w-[135px] sticky right-0 z-20 bg-gray-50 dark:bg-gray-900 border-l border-gray-100 dark:border-gray-800 shadow-[2px_0_4px_rgba(0,0,0,0.02)]">
                                            المستخدم
                                        </th>
                                        <th className="p-3.5 font-black text-gray-700 dark:text-gray-300 min-w-[90px] sticky right-[135px] z-20 bg-gray-50 dark:bg-gray-900 border-l border-gray-100 dark:border-gray-800 shadow-[2px_0_4px_rgba(0,0,0,0.02)]">
                                            الدور
                                        </th>
                                        {AVAILABLE_PERMISSIONS.map(p => (
                                            <th key={p.key} className="p-2.5 text-center font-bold text-gray-500 dark:text-gray-400 min-w-[72px] max-w-[85px] text-[10.5px] leading-tight">
                                                {p.label}
                                            </th>
                                        ))}
                                        <th className="p-3 text-center font-black text-gray-700 dark:text-gray-300 min-w-[60px]">تعديل</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-gray-50 dark:divide-gray-800/30">
                                    {employeesData.map(emp => {
                                        const empUsername = emp.username?.includes('@') ? emp.username : `@${emp.username}`;
                                        return (
                                        <tr key={emp.id} className="hover:bg-gray-50/30 dark:hover:bg-gray-900/20">
                                            <td className="p-3.5 sticky right-0 z-10 bg-card border-l border-gray-50 dark:border-gray-800/40 shadow-[2px_0_4px_rgba(0,0,0,0.02)]">
                                                <div className="font-black text-gray-900 dark:text-gray-100 truncate max-w-[125px]">{emp.first_name} {emp.last_name}</div>
                                                <div className="text-[10px] text-gray-400 font-bold truncate max-w-[125px] text-right">
                                                    <span dir="ltr" className="inline-block">{empUsername}</span>
                                                </div>
                                            </td>
                                            <td className="p-3.5 sticky right-[135px] z-10 bg-card border-l border-gray-50 dark:border-gray-800/40 shadow-[2px_0_4px_rgba(0,0,0,0.02)] whitespace-nowrap">
                                                <span className={`inline-flex items-center px-2 py-0.5 rounded text-[10px] font-black border whitespace-nowrap ${getRoleBadgeStyle(emp.role)}`}>
                                                    {getRoleName(emp.role)}
                                                </span>
                                            </td>
                                            {AVAILABLE_PERMISSIONS.map(p => {
                                                const hasPerm = emp.role === 'manager' || !!(emp.permissions && emp.permissions[p.key]);
                                                return (
                                                    <td key={p.key} className="p-2 text-center">
                                                        {hasPerm ? (
                                                            <span className="inline-flex items-center justify-center w-5 h-5 rounded-full bg-emerald-50 dark:bg-emerald-950/40 text-emerald-600 border border-emerald-200 dark:border-emerald-800/40">
                                                                <Check className="w-3 h-3" />
                                                            </span>
                                                        ) : (
                                                            <span className="inline-flex items-center justify-center w-5 h-5 rounded-full bg-gray-50 dark:bg-gray-800/40 text-gray-300 dark:text-gray-600">
                                                                <X className="w-3 h-3" />
                                                            </span>
                                                        )}
                                                    </td>
                                                );
                                            })}
                                            <td className="p-3 text-center">
                                                <button
                                                    onClick={() => handleOpenPermissionsModal(emp)}
                                                    className="p-1.5 bg-blue-50 dark:bg-blue-950/30 text-blue-600 hover:bg-blue-100 rounded-lg transition-all"
                                                    title="تعديل صلاحيات هذا الموظف"
                                                >
                                                    <Pencil className="w-3.5 h-3.5" />
                                                </button>
                                            </td>
                                        </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    </section>
                )}

                {/* Tab 3: AI Predictive Rostering */}
                {activeTab === 'rostering' && (
                    <StaffRosteringView onRosterApplied={() => fetchEmployees()} />
                )}
            </main>

            {/* Permissions Modal */}
            <Modal
                isOpen={isPermModalOpen}
                onClose={() => setIsPermModalOpen(false)}
                title={`صلاحيات المستخدم: ${selectedEmployeeForPerms?.first_name} ${selectedEmployeeForPerms?.last_name}`}
            >
                <div className="space-y-4">
                    {/* User Info & Quick Actions */}
                    <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 p-3.5 rounded-xl bg-blue-50/50 dark:bg-blue-950/20 border border-blue-100 dark:border-blue-900/30">
                        <div>
                            <span className="text-xs font-black text-gray-900 dark:text-white block">
                                الدور الحالي: {getRoleName(selectedEmployeeForPerms?.role || '')}
                            </span>
                            <span className="text-[10px] text-gray-400 font-bold block mt-0.5">
                                حدد الشاشات والوظائف التي يُسمح لهذا المستخدم بدخولها والعمل عليها
                            </span>
                        </div>
                        <div className="flex items-center gap-1.5 self-start sm:self-auto">
                            <button
                                type="button"
                                onClick={() => handleSetAllPermissions(true)}
                                className="px-2.5 py-1 bg-white dark:bg-gray-900 text-blue-600 dark:text-blue-400 border border-blue-200 dark:border-blue-800 rounded-lg text-[10px] font-black hover:bg-blue-50 transition-all"
                            >
                                منح الكل
                            </button>
                            <button
                                type="button"
                                onClick={() => handleSetAllPermissions(false)}
                                className="px-2.5 py-1 bg-white dark:bg-gray-900 text-gray-500 border border-gray-200 dark:border-gray-700 rounded-lg text-[10px] font-black hover:bg-gray-50 transition-all"
                            >
                                إلغاء الكل
                            </button>
                        </div>
                    </div>

                    {/* Permissions Checklist Grid */}
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 max-h-[50vh] overflow-y-auto p-1">
                        {AVAILABLE_PERMISSIONS.map((perm) => {
                            const isChecked = !!tempPermissions[perm.key];

                            return (
                                <div
                                    key={perm.key}
                                    onClick={() => handleTogglePermission(perm.key)}
                                    className={`p-3 rounded-xl border cursor-pointer transition-all flex items-start justify-between gap-3 ${
                                        isChecked
                                            ? 'bg-blue-50/40 dark:bg-blue-950/20 border-blue-200 dark:border-blue-800/60 shadow-xs'
                                            : 'bg-gray-50/30 dark:bg-gray-900/20 border-gray-200/60 dark:border-gray-800 hover:bg-gray-50 dark:hover:bg-gray-800/40'
                                    }`}
                                >
                                    <div className="min-w-0">
                                        <div className="flex items-center gap-1.5">
                                            <span className="text-xs font-black text-gray-900 dark:text-gray-100">
                                                {perm.label}
                                            </span>
                                            <span className="text-[9px] font-bold px-1.5 py-0.2 rounded bg-gray-100 dark:bg-gray-800 text-gray-500">
                                                {perm.group}
                                            </span>
                                        </div>
                                        <p className="text-[10px] text-gray-400 dark:text-gray-500 font-medium mt-0.5 line-clamp-1">
                                            {perm.description}
                                        </p>
                                    </div>

                                    <div className={`w-5 h-5 rounded-md flex items-center justify-center shrink-0 transition-all ${
                                        isChecked
                                            ? 'bg-blue-600 text-white shadow-xs'
                                            : 'border border-gray-300 dark:border-gray-700 bg-white dark:bg-gray-900'
                                    }`}>
                                        {isChecked && <Check className="w-3.5 h-3.5 stroke-[3]" />}
                                    </div>
                                </div>
                            );
                        })}
                    </div>

                    {/* Save Button */}
                    <div className="pt-2">
                        <button
                            type="button"
                            disabled={isSavingPerms}
                            onClick={handleSavePermissions}
                            className="w-full h-11 bg-blue-600 hover:bg-blue-700 disabled:opacity-50 text-white rounded-xl font-black text-xs shadow-lg shadow-blue-600/20 flex items-center justify-center gap-2 transition-all active:scale-95"
                        >
                            <Save className="w-4 h-4" />
                            {isSavingPerms ? 'جاري حفظ الصلاحيات...' : 'حفظ واعتماد الصلاحيات'}
                        </button>
                    </div>
                </div>
            </Modal>

            {/* Fingerprint & Biometric Enrollment Modal */}
            <Modal
                isOpen={isFingerprintModalOpen}
                onClose={() => setIsFingerprintModalOpen(false)}
                title={`تسجيل البصمة البيومترية - ${selectedEmpForFingerprint ? selectedEmpForFingerprint.first_name + ' ' + selectedEmpForFingerprint.last_name : ''}`}
            >
                <div className="space-y-4" dir="rtl">
                    {/* Method Selector Tabs */}
                    <div className="grid grid-cols-2 gap-2 bg-gray-100 dark:bg-gray-800/60 p-1.5 rounded-2xl">
                        <button
                            type="button"
                            onClick={() => { setActiveBiometricTab('smartphone'); setEnrollMsg(null); }}
                            className={`flex items-center justify-center gap-2 py-2.5 px-3 rounded-xl font-black text-xs transition-all ${
                                activeBiometricTab === 'smartphone'
                                    ? 'bg-white dark:bg-gray-900 text-blue-600 dark:text-blue-400 shadow-sm'
                                    : 'text-gray-500 hover:text-gray-900 dark:hover:text-gray-200'
                            }`}
                        >
                            <Smartphone className="w-4 h-4" />
                            <span>بصمة الهاتف / المستشعر</span>
                        </button>
                        <button
                            type="button"
                            onClick={() => { setActiveBiometricTab('ethernet_terminal'); setEnrollMsg(null); }}
                            className={`flex items-center justify-center gap-2 py-2.5 px-3 rounded-xl font-black text-xs transition-all ${
                                activeBiometricTab === 'ethernet_terminal'
                                    ? 'bg-white dark:bg-gray-900 text-blue-600 dark:text-blue-400 shadow-sm'
                                    : 'text-gray-500 hover:text-gray-900 dark:hover:text-gray-200'
                            }`}
                        >
                            <Network className="w-4 h-4" />
                            <span>جهاز البصمة الشبكي (Cable EtherNet)</span>
                        </button>
                    </div>

                    {/* Tab 1: Smartphone / Laptop Biometric Sensor */}
                    {activeBiometricTab === 'smartphone' && (
                        <div className="space-y-4">
                            <div className="p-3 bg-blue-50/50 dark:bg-blue-950/20 border border-blue-100 dark:border-blue-900/30 rounded-xl text-xs text-blue-700 dark:text-blue-300">
                                <p className="font-bold flex items-center gap-2">
                                    <Fingerprint className="w-4 h-4 text-blue-600 shrink-0" />
                                    التعرف البيومتري المباشر عبر مستشعر الهاتف / الكمبيوتر (WebAuthn)
                                </p>
                                <p className="text-[11px] text-gray-500 dark:text-gray-400 mt-1 leading-relaxed">
                                    استخدام مستشعر البصمة الحقيقي بهاتفك (Android Fingerprint أو Touch ID أو Face ID) أو لابتوب العمل لتسجيل بصمة الموظف فورياً وبأعلى درجات الأمان دون أي ملفات صور.
                                </p>
                            </div>

                            <div className="flex flex-col items-center justify-center border-2 border-dashed border-blue-200 dark:border-blue-900/40 rounded-2xl p-8 bg-blue-50/20 dark:bg-blue-950/10">
                                <div className={`relative w-28 h-28 rounded-full flex items-center justify-center transition-all duration-300 ${
                                    isEnrollingFingerprint
                                        ? 'bg-blue-500/20 animate-pulse scale-105 shadow-[0_0_25px_rgba(37,99,235,0.35)]'
                                        : 'bg-blue-100 dark:bg-blue-900/30'
                                }`}>
                                    <Fingerprint className={`w-14 h-14 transition-all duration-300 ${
                                        isEnrollingFingerprint
                                            ? 'text-blue-600 animate-bounce'
                                            : 'text-blue-600 dark:text-blue-400'
                                    }`} />
                                </div>
                                <h4 className="text-sm font-black text-gray-800 dark:text-gray-200 mt-4 mb-1">
                                    {isEnrollingFingerprint ? 'جاري قراءة البصمة من المستشعر...' : 'جاهز للمسح البيومتري'}
                                </h4>
                                <p className="text-xs text-gray-400 font-bold text-center max-w-xs">
                                    اضغط على الزر أدناه ثم ضع إصبعك على مستشعر البصمة الخاص بهاتفك أو لابتوبك
                                </p>
                            </div>

                            <button
                                type="button"
                                disabled={isEnrollingFingerprint}
                                onClick={handleSmartphoneEnroll}
                                className="w-full h-12 bg-blue-600 hover:bg-blue-700 disabled:opacity-50 text-white rounded-xl font-black text-xs shadow-lg shadow-blue-600/20 flex items-center justify-center gap-2 transition-all active:scale-95"
                            >
                                <Smartphone className="w-4 h-4" />
                                {isEnrollingFingerprint ? 'جاري تفعيل مستشعر البصمة...' : 'بدء مسح بصمة الهاتف / الجهاز الذكي'}
                            </button>
                        </div>
                    )}

                    {/* Tab 2: Ethernet Cable Network Biometric Terminal (Cable EtherNet) */}
                    {activeBiometricTab === 'ethernet_terminal' && (
                        <div className="space-y-4">
                            <div className="p-3 bg-cyan-50/60 dark:bg-cyan-950/20 border border-cyan-200/80 dark:border-cyan-800/40 rounded-xl text-xs text-cyan-900 dark:text-cyan-200">
                                <p className="font-black flex items-center gap-2 text-cyan-800 dark:text-cyan-300">
                                    <Network className="w-4 h-4 text-cyan-600 shrink-0" />
                                    <span>جهاز البصمة الشبكي عبر كابل الإيثرنت (Cable EtherNet)</span>
                                </p>
                                <p className="text-[11px] text-cyan-800/80 dark:text-cyan-300/80 mt-1 leading-relaxed font-bold">
                                    ربط واعتماد بصمة الموظف بجهاز البصمة الشبكي المعلق بالفرع عبر كابل الشبكة RJ45.
                                </p>
                            </div>

                            {/* Central Configuration Card (SuperDev Managed) */}
                            <div className="p-4 bg-gray-50 dark:bg-gray-800/50 border border-gray-200 dark:border-gray-700/80 rounded-2xl space-y-3">
                                <div className="flex items-center justify-between text-xs pb-2 border-b border-gray-200 dark:border-gray-700">
                                    <span className="font-black text-gray-700 dark:text-gray-300 flex items-center gap-1.5">
                                        <Cable className="w-4 h-4 text-cyan-600" />
                                        جهاز البصمة الشبكي المعتمد:
                                    </span>
                                    <span className="font-mono font-bold text-xs bg-cyan-100 dark:bg-cyan-950/50 text-cyan-700 dark:text-cyan-300 px-2.5 py-0.5 rounded-lg border border-cyan-200 dark:border-cyan-800/50">
                                        {settings?.biometric_device_ip || DEFAULT_ETHERNET_IP}:{settings?.biometric_device_port || DEFAULT_ETHERNET_PORT}
                                    </span>
                                </div>
                                <p className="text-[10px] text-gray-400 font-medium leading-relaxed">
                                    * إعدادات الشبكة ومنافذ الاتصال تدار حصرياً من شاشة الإعدادات بواسطة SuperDev (ظافر وأيوب).
                                </p>

                                {/* Terminal Employee ID Input */}
                                <div className="space-y-1.5 pt-1 text-right">
                                    <label className="text-xs font-black text-gray-700 dark:text-gray-300 block">
                                        رقم الموظف على جهاز البصمة (PIN / Terminal User ID):
                                    </label>
                                    <input
                                        type="text"
                                        value={terminalEmployeeId}
                                        onChange={(e) => setTerminalEmployeeId(e.target.value)}
                                        placeholder={String(selectedEmpForFingerprint?.id || '1')}
                                        className="w-full px-3 py-2.5 rounded-xl bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-700 font-mono text-sm font-bold text-gray-900 dark:text-white text-center focus:ring-2 focus:ring-cyan-500 outline-none"
                                    />
                                    <span className="text-[10px] text-gray-400 block">
                                        أدخل رقم الموظف المسجل به في جهاز البصمة (مثال: {selectedEmpForFingerprint?.id || 1}).
                                    </span>
                                </div>
                            </div>

                            {/* Main Action Button */}
                            <button
                                type="button"
                                disabled={isEnrollingFingerprint}
                                onClick={handleEthernetEnroll}
                                className="w-full h-11 bg-cyan-600 hover:bg-cyan-700 disabled:opacity-50 text-white rounded-xl font-black text-xs shadow-lg shadow-cyan-600/20 flex items-center justify-center gap-2 transition-all active:scale-95 cursor-pointer"
                            >
                                <Network className="w-4 h-4" />
                                {isEnrollingFingerprint 
                                    ? 'جاري الربط مع جهاز البصمة الشبكي...' 
                                    : 'اعتماد وربط البصمة بالموظف'
                                }
                            </button>
                        </div>
                    )}

                    {/* Feedback Messages */}
                    {enrollMsg && (
                        <div className={`p-3 rounded-xl flex items-center gap-2 text-xs font-bold ${
                            enrollMsg.type === 'success'
                                ? 'bg-emerald-50 dark:bg-emerald-950/30 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800/40'
                                : 'bg-rose-50 dark:bg-rose-950/30 text-rose-700 dark:text-rose-300 border border-rose-200 dark:border-rose-800/40'
                        }`}>
                            {enrollMsg.type === 'success' ? (
                                <CheckCircle2 className="w-4 h-4 shrink-0" />
                            ) : (
                                <AlertCircle className="w-4 h-4 shrink-0" />
                            )}
                            <span>{enrollMsg.text}</span>
                        </div>
                    )}
                </div>
            </Modal>

            {/* Employee Add/Edit Modal */}
            <Modal
                isOpen={isModalOpen}
                onClose={() => setIsModalOpen(false)}
                title={editingItem ? 'تعديل بيانات موظف' : 'إضافة موظف جديد'}
            >
                <form onSubmit={handleSubmit} autoComplete="off" className="space-y-4">
                    <div className="grid grid-cols-2 gap-4">
                        <div className="space-y-1">
                            <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">الاسم الأول</label>
                            <input
                                type="text"
                                value={formData.first_name}
                                onChange={(e) => setFormData({ ...formData, first_name: e.target.value })}
                                autoComplete="given-name"
                                className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10"
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">اسم العائلة</label>
                            <input
                                type="text"
                                value={formData.last_name}
                                onChange={(e) => setFormData({ ...formData, last_name: e.target.value })}
                                autoComplete="family-name"
                                className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10"
                                required
                            />
                        </div>
                    </div>
                    <div className="grid grid-cols-2 gap-4">
                        <div className="space-y-1">
                            <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">اسم المستخدم</label>
                            <input
                                type="text"
                                value={formData.username}
                                onChange={(e) => setFormData({ ...formData, username: e.target.value })}
                                autoComplete="username"
                                className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10"
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">الدور الوظيفي</label>
                            <select
                                value={formData.role}
                                onChange={(e) => setFormData({ ...formData, role: e.target.value })}
                                className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10 appearance-none"
                                required
                            >
                                <option value="waiter">نادل</option>
                                <option value="cashier">كاشير</option>
                                <option value="chef">طاهٍ</option>
                                <option value="manager">مدير</option>
                            </select>
                        </div>
                    </div>
                    <div className="space-y-1">
                        <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">رقم الهاتف (اختياري)</label>
                        <input
                            type="tel"
                            value={formData.phone_number}
                            onChange={(e) => setFormData({ ...formData, phone_number: e.target.value })}
                            autoComplete="tel"
                            className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10"
                            placeholder="09XXXXXXXX (اختياري)"
                        />
                    </div>
                    <div className="space-y-1">
                        <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">المرتب الأساسي الشهري (د.ل)</label>
                        <input
                            type="number"
                            step="0.01"
                            value={formData.basic_salary || ''}
                            onChange={(e) => setFormData({ ...formData, basic_salary: parseFloat(e.target.value) || 0 })}
                            className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10 font-mono"
                            placeholder="مثال: 1800.00"
                        />
                    </div>
                    {/* سياسة مواعيد العمل والخصم المعتمدة من Admin */}
                    <div className="p-3 bg-amber-50/50 dark:bg-amber-950/20 border border-amber-200/60 dark:border-amber-800/40 rounded-xl space-y-3">
                        <div className="flex items-center gap-2">
                            <Clock className="w-4 h-4 text-amber-600" />
                            <span className="text-xs font-black text-amber-900 dark:text-amber-200">
                                سياسة مواعيد الدوام للبصمة وخصم التأخير (إدارة Admin)
                            </span>
                        </div>
                        <div className="grid grid-cols-2 gap-3">
                            <div className="space-y-1">
                                <label className="text-[10px] font-black text-gray-500 block">موعد الحضور المجدول</label>
                                <input
                                    type="time"
                                    value={formData.work_start_time || '09:00'}
                                    onChange={(e) => setFormData({ ...formData, work_start_time: e.target.value })}
                                    className="w-full h-9 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 text-xs font-bold font-mono outline-none focus:ring-2 focus:ring-amber-500/20"
                                />
                            </div>
                            <div className="space-y-1">
                                <label className="text-[10px] font-black text-gray-500 block">موعد الانصراف المجدول</label>
                                <input
                                    type="time"
                                    value={formData.work_end_time || '17:00'}
                                    onChange={(e) => setFormData({ ...formData, work_end_time: e.target.value })}
                                    className="w-full h-9 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 text-xs font-bold font-mono outline-none focus:ring-2 focus:ring-amber-500/20"
                                />
                            </div>
                        </div>
                        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                            <div className="space-y-1">
                                <label className="text-[10px] font-black text-gray-500 block">فترة السماح بالتأخير (دقائق)</label>
                                <input
                                    type="number"
                                    min="0"
                                    value={formData.late_grace_period_minutes !== undefined ? formData.late_grace_period_minutes : 15}
                                    onChange={(e) => setFormData({ ...formData, late_grace_period_minutes: parseInt(e.target.value) || 0 })}
                                    className="w-full h-9 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 text-xs font-bold font-mono outline-none focus:ring-2 focus:ring-amber-500/20"
                                    placeholder="15 دقيقة"
                                />
                            </div>
                            <div className="space-y-1">
                                <label className="text-[10px] font-black text-gray-500 block">خصم التأخير (د.ل)</label>
                                <input
                                    type="number"
                                    step="0.01"
                                    min="0"
                                    value={formData.late_deduction_amount !== undefined ? formData.late_deduction_amount : 0}
                                    onChange={(e) => setFormData({ ...formData, late_deduction_amount: parseFloat(e.target.value) || 0 })}
                                    className="w-full h-9 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 text-xs font-bold font-mono outline-none focus:ring-2 focus:ring-amber-500/20"
                                    placeholder="0.00 د.ل"
                                />
                            </div>
                            <div className="space-y-1">
                                <label className="text-[10px] font-black text-gray-500 block">خصم الغياب لليوم (د.ل)</label>
                                <input
                                    type="number"
                                    step="0.01"
                                    min="0"
                                    value={formData.absence_deduction_amount !== undefined ? formData.absence_deduction_amount : 0}
                                    onChange={(e) => setFormData({ ...formData, absence_deduction_amount: parseFloat(e.target.value) || 0 })}
                                    className="w-full h-9 bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl px-3 text-xs font-bold font-mono outline-none focus:ring-2 focus:ring-amber-500/20"
                                    placeholder="0 = راتب اليوم"
                                />
                            </div>
                        </div>
                        <p className="text-[10px] text-gray-400 font-semibold leading-relaxed">
                            * بعد موعد الحضور المجدول (وانتهاء فترة السماح)، سيتم تطبيق قيمة خصم التأخير المحددة أعلاه. وفي حال غياب الموظف سيتم تطبيق قيمة خصم الغياب اليومي (أو خصم راتب اليوم تلقائياً إذا كانت القيمة 0).
                        </p>
                    </div>

                    <div className="space-y-1">
                        <label className="text-[10px] font-black text-gray-400 uppercase tracking-widest mr-1">كلمة المرور {editingItem && '(اختياري لتغييرها)'}</label>
                        <input
                            type="password"
                            value={formData.password}
                            onChange={(e) => setFormData({ ...formData, password: e.target.value })}
                            autoComplete="new-password"
                            className="w-full h-10 bg-gray-50 dark:bg-gray-950/40 border border-gray-100 dark:border-gray-800 rounded-xl px-4 text-sm font-bold outline-none focus:ring-2 focus:ring-blue-600/10"
                            required={!editingItem}
                        />
                    </div>
                    <button
                        type="submit"
                        className="w-full h-11 bg-blue-600 hover:bg-blue-700 text-white rounded-xl font-black shadow-lg shadow-blue-600/20 flex items-center justify-center gap-2 transition-all active:scale-95"
                    >
                        <Save className="w-4 h-4" />
                        {editingItem ? 'تحديث البيانات' : 'إضافة موظف'}
                    </button>
                </form>
            </Modal>
        </div>
    );
}
