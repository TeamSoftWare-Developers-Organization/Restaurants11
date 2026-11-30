'use client';

import React, { useState, useEffect, useMemo } from 'react';
import { 
  X, Printer, Download, Calendar, TrendingUp, ShoppingBag, 
  DollarSign, CreditCard, Clock, CheckCircle2, AlertCircle, 
  BarChart2, RefreshCw, Filter, Layers, PieChart
} from 'lucide-react';
import { orderService, Order } from '@/services/orderService';

interface ExecutiveReportsModalProps {
  isOpen: boolean;
  onClose: () => void;
}

type DateRangeFilter = 'today' | 'yesterday' | 'week' | 'month' | 'all';

export default function ExecutiveReportsModal({ isOpen, onClose }: ExecutiveReportsModalProps) {
  const [orders, setOrders] = useState<Order[]>([]);
  const [loading, setLoading] = useState<boolean>(false);
  const [error, setError] = useState<string | null>(null);
  const [dateRange, setDateRange] = useState<DateRangeFilter>('today');
  const [statusFilter, setStatusFilter] = useState<string>('ALL');

  useEffect(() => {
    if (isOpen) {
      loadReportData();
    }
  }, [isOpen]);

  const loadReportData = async () => {
    try {
      setLoading(true);
      setError(null);
      const data = await orderService.getOrders();
      setOrders(Array.isArray(data) ? data : []);
    } catch (err: any) {
      console.error('Error fetching report data:', err);
      setError('تعذر تحميل بيانات الفواتير والتقارير. يرجى التأكد من تشغيل الخادم.');
    } finally {
      setLoading(false);
    }
  };

  // Filter orders based on selected date range and status
  const filteredOrders = useMemo(() => {
    const now = new Date();
    const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const yesterdayStart = new Date(todayStart);
    yesterdayStart.setDate(yesterdayStart.getDate() - 1);
    const yesterdayEnd = new Date(todayStart);
    
    const weekStart = new Date(todayStart);
    weekStart.setDate(weekStart.getDate() - 7);

    const monthStart = new Date(now.getFullYear(), now.getMonth(), 1);

    return orders.filter(order => {
      // Status filter
      if (statusFilter !== 'ALL' && order.status !== statusFilter) {
        return false;
      }

      if (!order.order_date_time) return true;
      const orderDate = new Date(order.order_date_time);

      if (dateRange === 'today') {
        return orderDate >= todayStart;
      } else if (dateRange === 'yesterday') {
        return orderDate >= yesterdayStart && orderDate < yesterdayEnd;
      } else if (dateRange === 'week') {
        return orderDate >= weekStart;
      } else if (dateRange === 'month') {
        return orderDate >= monthStart;
      }
      return true; // 'all'
    });
  }, [orders, dateRange, statusFilter]);

  // Aggregate stats
  const metrics = useMemo(() => {
    let totalGrossSales = 0;
    let totalDiscount = 0;
    let completedOrders = 0;
    let cancelledOrders = 0;
    let cashSales = 0;
    let cardSales = 0;
    let otherSales = 0;
    const itemSalesMap: Record<string, { name: string; quantity: number; revenue: number }> = {};

    filteredOrders.forEach(order => {
      const amount = Number(order.total_amount || 0);
      const discount = Number(order.discount_amount || 0);

      if (order.status === 'COMPLETED' || order.status === 'PAID' || order.status === 'CLOSED') {
        completedOrders++;
        totalGrossSales += amount;
        totalDiscount += discount;

        // Breakdown payments
        if (order.payments && order.payments.length > 0) {
          order.payments.forEach(p => {
            const pMethod = (p.payment_method || '').toUpperCase();
            const pAmount = Number(p.amount || 0);
            if (pMethod.includes('CASH') || pMethod.includes('نقدي')) {
              cashSales += pAmount;
            } else if (pMethod.includes('CARD') || pMethod.includes('بطاقة') || pMethod.includes('MADA')) {
              cardSales += pAmount;
            } else {
              otherSales += pAmount;
            }
          });
        } else {
          cashSales += amount; // default fallback if no explicit payment split
        }

        // Breakdown items
        if (order.items && order.items.length > 0) {
          order.items.forEach(it => {
            const itemName = it.menu_item?.name || 'صنف غير محدد';
            const qty = Number(it.quantity || 0);
            const lineTotal = qty * Number(it.unit_price || 0);

            if (!itemSalesMap[itemName]) {
              itemSalesMap[itemName] = { name: itemName, quantity: 0, revenue: 0 };
            }
            itemSalesMap[itemName].quantity += qty;
            itemSalesMap[itemName].revenue += lineTotal;
          });
        }
      } else if (order.status === 'CANCELLED' || order.status === 'VOID') {
        cancelledOrders++;
      } else {
        // Pending / Open orders
        totalGrossSales += amount;
      }
    });

    const netSales = Math.max(0, totalGrossSales - totalDiscount);
    const avgTicket = completedOrders > 0 ? netSales / completedOrders : 0;
    const topItems = Object.values(itemSalesMap)
      .sort((a, b) => b.revenue - a.revenue)
      .slice(0, 5);

    return {
      totalGrossSales,
      totalDiscount,
      netSales,
      orderCount: filteredOrders.length,
      completedOrders,
      cancelledOrders,
      avgTicket,
      cashSales,
      cardSales,
      otherSales,
      topItems
    };
  }, [filteredOrders]);

  const handlePrint = () => {
    window.print();
  };

  const handleExportCSV = () => {
    if (filteredOrders.length === 0) return;
    const headers = ['رقم الطلب', 'التاريخ والوقت', 'الحالة', 'الإجمالي', 'الخصم', 'الصافي'];
    const rows = filteredOrders.map(o => [
      `#${o.id}`,
      new Date(o.order_date_time).toLocaleString('ar-SA'),
      o.status,
      Number(o.total_amount || 0).toFixed(2),
      Number(o.discount_amount || 0).toFixed(2),
      (Number(o.total_amount || 0) - Number(o.discount_amount || 0)).toFixed(2)
    ]);

    const csvContent = "data:text/csv;charset=utf-8,\uFEFF" 
      + [headers.join(','), ...rows.map(e => e.join(','))].join('\n');
    const encodedUri = encodeURI(csvContent);
    const link = document.createElement('a');
    link.setAttribute('href', encodedUri);
    link.setAttribute('download', `sales-report-${dateRange}-${new Date().toISOString().slice(0, 10)}.csv`);
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
  };

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-6 bg-black/60 backdrop-blur-sm animate-in fade-in duration-200">
      <div 
        className="bg-card dark:bg-[#121824] border border-gray-100 dark:border-gray-800 rounded-3xl w-full max-w-5xl max-h-[92vh] flex flex-col shadow-2xl overflow-hidden print:w-full print:max-h-none print:shadow-none print:border-none print:rounded-none"
        dir="rtl"
      >
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-gray-100 dark:border-gray-800/80 bg-gray-50/50 dark:bg-[#151c2c]/70 print:hidden">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-2xl bg-indigo-600/10 dark:bg-indigo-500/20 text-indigo-600 dark:text-indigo-400 flex items-center justify-center font-bold">
              <BarChart2 className="w-5 h-5" />
            </div>
            <div>
              <h2 className="text-lg font-black text-gray-900 dark:text-white flex items-center gap-2">
                تقرير المبيعات والعمليات التنفيذي
                <span className="text-xs font-semibold px-2.5 py-0.5 rounded-full bg-indigo-50 dark:bg-indigo-950/60 text-indigo-600 dark:text-indigo-400 border border-indigo-200 dark:border-indigo-800/50">
                  لوحة الإدارة
                </span>
              </h2>
              <p className="text-xs text-gray-400 font-medium">ملخص تحليلي للفواتير والمبيعات ومصادر الدفع</p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={loadReportData}
              disabled={loading}
              className="p-2 rounded-xl text-gray-400 hover:text-gray-900 dark:hover:text-white hover:bg-gray-100 dark:hover:bg-gray-800 transition-all cursor-pointer"
              title="تحديث البيانات"
            >
              <RefreshCw className={`w-4 h-4 ${loading ? 'animate-spin text-indigo-500' : ''}`} />
            </button>
            <button
              onClick={handlePrint}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-gray-100 dark:bg-gray-800 text-gray-700 dark:text-gray-300 hover:bg-gray-200 dark:hover:bg-gray-700 text-xs font-bold transition-all cursor-pointer"
            >
              <Printer className="w-4 h-4 text-indigo-500" />
              <span>طباعة</span>
            </button>
            <button
              onClick={handleExportCSV}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-700 text-white text-xs font-bold transition-all shadow-md shadow-indigo-600/20 cursor-pointer"
            >
              <Download className="w-4 h-4" />
              <span>تصدير CSV</span>
            </button>
            <button
              onClick={onClose}
              className="p-2 rounded-xl text-gray-400 hover:text-rose-500 hover:bg-rose-50 dark:hover:bg-rose-950/30 transition-all cursor-pointer"
            >
              <X className="w-5 h-5" />
            </button>
          </div>
        </div>

        {/* Print Only Header */}
        <div className="hidden print:block p-6 text-center border-b border-gray-200">
          <h1 className="text-2xl font-black text-gray-900">نظام إدارة المطاعم | RestoSystem</h1>
          <p className="text-sm text-gray-600">تقرير المبيعات والعمليات</p>
          <p className="text-xs text-gray-400 mt-1">تاريخ الطباعة: {new Date().toLocaleString('ar-SA')}</p>
        </div>

        {/* Filter bar */}
        <div className="px-6 py-3 border-b border-gray-100 dark:border-gray-800 flex flex-wrap items-center justify-between gap-3 bg-white dark:bg-[#121824] print:hidden">
          {/* Time Ranges */}
          <div className="flex items-center gap-1.5 bg-gray-100/80 dark:bg-gray-900/60 p-1 rounded-xl">
            {(['today', 'yesterday', 'week', 'month', 'all'] as DateRangeFilter[]).map((tab) => {
              const labels: Record<DateRangeFilter, string> = {
                today: 'اليوم',
                yesterday: 'أمس',
                week: 'آخر 7 أيام',
                month: 'هذا الشهر',
                all: 'كافة الفترات'
              };
              return (
                <button
                  key={tab}
                  onClick={() => setDateRange(tab)}
                  className={`px-3 py-1.5 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                    dateRange === tab
                      ? 'bg-indigo-600 text-white shadow-xs'
                      : 'text-gray-600 dark:text-gray-400 hover:text-gray-900 dark:hover:text-white'
                  }`}
                >
                  {labels[tab]}
                </button>
              );
            })}
          </div>

          {/* Status selector */}
          <div className="flex items-center gap-2 text-xs">
            <span className="text-gray-400 font-medium flex items-center gap-1">
              <Filter className="w-3.5 h-3.5" /> تصفية الحالة:
            </span>
            <select
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value)}
              className="bg-gray-50 dark:bg-gray-900/60 border border-gray-200 dark:border-gray-800 rounded-lg px-2.5 py-1 text-xs font-bold text-gray-700 dark:text-gray-300 outline-hidden"
            >
              <option value="ALL">جميع الحالات</option>
              <option value="COMPLETED">مكتملة ومغلقة</option>
              <option value="PENDING">معلقة / قيد التحضير</option>
              <option value="CANCELLED">ملغاة</option>
            </select>
          </div>
        </div>

        {/* Body content */}
        <div className="flex-1 overflow-y-auto p-6 space-y-6">
          {error && (
            <div className="p-4 rounded-2xl bg-rose-50 dark:bg-rose-950/30 border border-rose-200 dark:border-rose-900/50 flex items-center gap-3 text-rose-600 dark:text-rose-400 text-xs font-bold">
              <AlertCircle className="w-4 h-4 shrink-0" />
              <span>{error}</span>
            </div>
          )}

          {/* Summary KPI Cards */}
          <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
            <div className="bg-gray-50 dark:bg-gray-900/40 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-4">
              <div className="flex items-center justify-between mb-2">
                <span className="text-xs font-bold text-gray-400">صافي المبيعات</span>
                <div className="w-8 h-8 rounded-xl bg-emerald-500/10 text-emerald-500 flex items-center justify-center">
                  <DollarSign className="w-4 h-4" />
                </div>
              </div>
              <div className="text-2xl font-black text-gray-900 dark:text-white">
                {metrics.netSales.toLocaleString('ar-SA', { minimumFractionDigits: 2 })} <span className="text-xs font-medium text-gray-400">د.ل</span>
              </div>
              <div className="text-[10px] text-gray-400 mt-1 font-semibold">
                إجمالي قبل الخصم: {metrics.totalGrossSales.toFixed(2)} د.ل
              </div>
            </div>

            <div className="bg-gray-50 dark:bg-gray-900/40 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-4">
              <div className="flex items-center justify-between mb-2">
                <span className="text-xs font-bold text-gray-400">عدد الطلبات</span>
                <div className="w-8 h-8 rounded-xl bg-indigo-500/10 text-indigo-500 flex items-center justify-center">
                  <ShoppingBag className="w-4 h-4" />
                </div>
              </div>
              <div className="text-2xl font-black text-gray-900 dark:text-white">
                {metrics.orderCount} <span className="text-xs font-medium text-gray-400">طلب</span>
              </div>
              <div className="text-[10px] text-emerald-500 mt-1 font-semibold">
                {metrics.completedOrders} مكتمل • {metrics.cancelledOrders} ملغى
              </div>
            </div>

            <div className="bg-gray-50 dark:bg-gray-900/40 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-4">
              <div className="flex items-center justify-between mb-2">
                <span className="text-xs font-bold text-gray-400">متوسط قيمة الفاتورة</span>
                <div className="w-8 h-8 rounded-xl bg-cyan-500/10 text-cyan-500 flex items-center justify-center">
                  <TrendingUp className="w-4 h-4" />
                </div>
              </div>
              <div className="text-2xl font-black text-gray-900 dark:text-white">
                {metrics.avgTicket.toLocaleString('ar-SA', { minimumFractionDigits: 2 })} <span className="text-xs font-medium text-gray-400">د.ل</span>
              </div>
              <div className="text-[10px] text-gray-400 mt-1 font-semibold">
                متوسط الإنفاق للعميل
              </div>
            </div>

            <div className="bg-gray-50 dark:bg-gray-900/40 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-4">
              <div className="flex items-center justify-between mb-2">
                <span className="text-xs font-bold text-gray-400">الخصومات الممنوحة</span>
                <div className="w-8 h-8 rounded-xl bg-amber-500/10 text-amber-500 flex items-center justify-center">
                  <Clock className="w-4 h-4" />
                </div>
              </div>
              <div className="text-2xl font-black text-amber-600 dark:text-amber-400">
                {metrics.totalDiscount.toLocaleString('ar-SA', { minimumFractionDigits: 2 })} <span className="text-xs font-medium text-gray-400">د.ل</span>
              </div>
              <div className="text-[10px] text-gray-400 mt-1 font-semibold">
                إجمالي التخفيضات والخصم
              </div>
            </div>
          </div>

          {/* Payment Methods Breakdown & Top Selling Items */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
            {/* Payment Methods */}
            <div className="bg-gray-50/50 dark:bg-gray-900/30 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-5">
              <h3 className="text-xs font-bold text-gray-500 dark:text-gray-400 mb-4 flex items-center gap-2">
                <CreditCard className="w-4 h-4 text-indigo-500" />
                توزيع طرق الدفع والإيرادات
              </h3>
              <div className="space-y-3.5">
                <div>
                  <div className="flex justify-between text-xs font-bold mb-1">
                    <span className="text-gray-700 dark:text-gray-300">نقداً (Cash)</span>
                    <span className="text-gray-900 dark:text-white font-black">{metrics.cashSales.toFixed(2)} د.ل</span>
                  </div>
                  <div className="w-full bg-gray-200 dark:bg-gray-800 h-2 rounded-full overflow-hidden">
                    <div 
                      className="bg-emerald-500 h-full rounded-full transition-all duration-500"
                      style={{ width: `${metrics.netSales > 0 ? (metrics.cashSales / metrics.netSales) * 100 : 0}%` }}
                    />
                  </div>
                </div>

                <div>
                  <div className="flex justify-between text-xs font-bold mb-1">
                    <span className="text-gray-700 dark:text-gray-300">بطاقة / مصرفي (Card)</span>
                    <span className="text-gray-900 dark:text-white font-black">{metrics.cardSales.toFixed(2)} د.ل</span>
                  </div>
                  <div className="w-full bg-gray-200 dark:bg-gray-800 h-2 rounded-full overflow-hidden">
                    <div 
                      className="bg-indigo-500 h-full rounded-full transition-all duration-500"
                      style={{ width: `${metrics.netSales > 0 ? (metrics.cardSales / metrics.netSales) * 100 : 0}%` }}
                    />
                  </div>
                </div>

                {metrics.otherSales > 0 && (
                  <div>
                    <div className="flex justify-between text-xs font-bold mb-1">
                      <span className="text-gray-700 dark:text-gray-300">أخرى / آجل</span>
                      <span className="text-gray-900 dark:text-white font-black">{metrics.otherSales.toFixed(2)} د.ل</span>
                    </div>
                    <div className="w-full bg-gray-200 dark:bg-gray-800 h-2 rounded-full overflow-hidden">
                      <div 
                        className="bg-amber-500 h-full rounded-full transition-all duration-500"
                        style={{ width: `${metrics.netSales > 0 ? (metrics.otherSales / metrics.netSales) * 100 : 0}%` }}
                      />
                    </div>
                  </div>
                )}
              </div>
            </div>

            {/* Top Items */}
            <div className="bg-gray-50/50 dark:bg-gray-900/30 border border-gray-100 dark:border-gray-800/60 rounded-2xl p-5">
              <h3 className="text-xs font-bold text-gray-500 dark:text-gray-400 mb-4 flex items-center gap-2">
                <Layers className="w-4 h-4 text-emerald-500" />
                أكثر الوجبات والأصناف طلباً وإيراداً
              </h3>
              {metrics.topItems.length === 0 ? (
                <div className="text-center py-6 text-xs text-gray-400 font-medium">
                  لا توجد أصناف مسجلة في هذه الفترة
                </div>
              ) : (
                <div className="space-y-3">
                  {metrics.topItems.map((item, idx) => (
                    <div key={idx} className="flex items-center justify-between p-2 rounded-xl bg-white dark:bg-[#151c2c] border border-gray-100 dark:border-gray-800/50">
                      <div className="flex items-center gap-2.5">
                        <span className="w-5 h-5 rounded-md bg-indigo-50 dark:bg-indigo-950 text-indigo-600 dark:text-indigo-400 text-[10px] font-black flex items-center justify-center">
                          {idx + 1}
                        </span>
                        <span className="text-xs font-bold text-gray-800 dark:text-gray-200">{item.name}</span>
                      </div>
                      <div className="flex items-center gap-3 text-xs">
                        <span className="text-gray-400 font-semibold">{item.quantity} طلب</span>
                        <span className="text-indigo-600 dark:text-cyan-400 font-black">{item.revenue.toFixed(2)} د.ل</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>

          {/* Orders Log Table */}
          <div className="bg-white dark:bg-[#121824] border border-gray-100 dark:border-gray-800/80 rounded-2xl overflow-hidden shadow-xs">
            <div className="px-5 py-3.5 border-b border-gray-100 dark:border-gray-800 flex justify-between items-center">
              <h3 className="text-xs font-bold text-gray-700 dark:text-gray-300">سجل الفواتير والعمليات ({filteredOrders.length})</h3>
              <span className="text-[11px] text-gray-400">مرتبة من الأحدث إلى الأقدم</span>
            </div>
            <div className="overflow-x-auto max-h-72">
              <table className="w-full text-right text-xs">
                <thead className="bg-gray-50/80 dark:bg-gray-900/50 text-gray-500 dark:text-gray-400 font-bold border-b border-gray-100 dark:border-gray-800 sticky top-0 z-10">
                  <tr>
                    <th className="py-2.5 px-4">رقم الطلب</th>
                    <th className="py-2.5 px-4">التاريخ والوقت</th>
                    <th className="py-2.5 px-4">الطاولة</th>
                    <th className="py-2.5 px-4">عدد البنود</th>
                    <th className="py-2.5 px-4">الحالة</th>
                    <th className="py-2.5 px-4">الإجمالي</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-gray-100 dark:divide-gray-800/60 font-medium">
                  {filteredOrders.length === 0 ? (
                    <tr>
                      <td colSpan={6} className="py-8 text-center text-gray-400 font-semibold">
                        لا توجد طلبات مسجلة تطابق التصفية الحالية
                      </td>
                    </tr>
                  ) : (
                    filteredOrders.slice(0, 50).map((order) => (
                      <tr key={order.id} className="hover:bg-gray-50/50 dark:hover:bg-gray-800/30 transition-colors">
                        <td className="py-2.5 px-4 font-black text-gray-900 dark:text-white">#{order.id}</td>
                        <td className="py-2.5 px-4 text-gray-500 dark:text-gray-400">
                          {order.order_date_time ? new Date(order.order_date_time).toLocaleString('ar-SA') : '—'}
                        </td>
                        <td className="py-2.5 px-4 text-gray-600 dark:text-gray-300">
                          {order.table_number || 'سفري'}
                        </td>
                        <td className="py-2.5 px-4 text-gray-600 dark:text-gray-300">
                          {order.items?.length || 0}
                        </td>
                        <td className="py-2.5 px-4">
                          <span className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                            order.status === 'COMPLETED' || order.status === 'PAID'
                              ? 'bg-emerald-50 dark:bg-emerald-950/40 text-emerald-600 dark:text-emerald-400 border border-emerald-200 dark:border-emerald-800/50'
                              : order.status === 'CANCELLED'
                              ? 'bg-rose-50 dark:bg-rose-950/40 text-rose-600 dark:text-rose-400 border border-rose-200 dark:border-rose-800/50'
                              : 'bg-amber-50 dark:bg-amber-950/40 text-amber-600 dark:text-amber-400 border border-amber-200 dark:border-amber-800/50'
                          }`}>
                            {order.status === 'COMPLETED' ? 'مكتمل' : order.status === 'CANCELLED' ? 'ملغى' : order.status}
                          </span>
                        </td>
                        <td className="py-2.5 px-4 font-black text-gray-900 dark:text-white">
                          {Number(order.total_amount || 0).toFixed(2)} د.ل
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="px-6 py-3 bg-gray-50/50 dark:bg-[#151c2c]/70 border-t border-gray-100 dark:border-gray-800/80 flex items-center justify-between text-xs font-semibold text-gray-400 print:hidden">
          <span>نظام التقارير الذكي • متصل بالخادم المحلي</span>
          <button
            onClick={onClose}
            className="px-4 py-1.5 rounded-xl bg-gray-200 dark:bg-gray-800 text-gray-700 dark:text-gray-300 hover:bg-gray-300 dark:hover:bg-gray-700 font-bold transition-all cursor-pointer"
          >
            إغلاق
          </button>
        </div>
      </div>
    </div>
  );
}
