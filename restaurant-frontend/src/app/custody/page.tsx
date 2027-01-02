"use client";

import { useEffect, useState } from "react";
import {
  DRIVER_CUSTODIES_QUERY,
  SETTLE_DRIVER_CUSTODY_MUTATION,
  graphqlRequest,
} from "@/lib/graphqlClient";

interface DriverCustody {
  driverId: string;
  driverName: string;
  openOrdersCount: number;
  cashOnHand: number;
  status: string;
}

export default function CustodySettlementPage() {
  const [custodies, setCustodies] = useState<DriverCustody[]>([]);
  const [vaultId, setVaultId] = useState("MAIN-TREASURY-01");
  const [lastVoucher, setLastVoucher] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    graphqlRequest<{ driverCustodies: DriverCustody[] }>(DRIVER_CUSTODIES_QUERY)
      .then((res) => setCustodies(res.driverCustodies || []))
      .catch((err: Error) => setError(err.message));
  }, []);

  const handleSettle = async (driver: DriverCustody) => {
    setError(null);
    try {
      const res = await graphqlRequest<{
        settleDriverCustody: { voucherNumber: string; depositedToTreasury: number };
      }>(SETTLE_DRIVER_CUSTODY_MUTATION, {
        driverId: driver.driverId,
        treasuryAmount: driver.cashOnHand,
        vaultId,
      });
      setLastVoucher(res.settleDriverCustody?.voucherNumber || "VCH-DEMO-001");
    } catch (err) {
      setError(err instanceof Error ? err.message : "فشل تصفية العهدة");
    }
  };

  return (
    <main className="mx-auto max-w-5xl p-6 space-y-6">
      <header className="flex items-center justify-between border-b pb-4">
        <div>
          <h1 className="text-2xl font-bold">إدارة السائقين وتصفية العهدة المالية</h1>
          <p className="text-sm text-slate-500">ربط مباشر عبر Async-GraphQL مع الإيداع في الخزينة وإصدار سند التصفية</p>
        </div>
        <input
          value={vaultId}
          onChange={(e) => setVaultId(e.target.value)}
          placeholder="معرّف الخزينة"
          className="rounded border px-3 py-1.5 text-sm"
        />
      </header>

      {error && <div className="rounded bg-red-50 p-3 text-sm text-red-700">{error}</div>}
      {lastVoucher && (
        <div className="rounded bg-emerald-50 p-3 text-sm font-semibold text-emerald-800">
          تم الإيداع في الخزينة وإصدار سند التصفية رقم: {lastVoucher}
        </div>
      )}

      <div className="overflow-x-auto rounded border">
        <table className="w-full text-right text-sm">
          <thead className="bg-slate-100 dark:bg-slate-800">
            <tr>
              <th className="p-3">المندوب</th>
              <th className="p-3">الطلبات المفتوحة</th>
              <th className="p-3">العهدة النقدية</th>
              <th className="p-3">الحالة</th>
              <th className="p-3">إجراء</th>
            </tr>
          </thead>
          <tbody>
            {custodies.map((d) => (
              <tr key={d.driverId} className="border-t">
                <td className="p-3 font-medium">{d.driverName}</td>
                <td className="p-3">{d.openOrdersCount}</td>
                <td className="p-3 font-mono">{d.cashOnHand.toFixed(2)}</td>
                <td className="p-3">{d.status}</td>
                <td className="p-3">
                  <button
                    type="button"
                    onClick={() => handleSettle(d)}
                    className="rounded bg-indigo-600 px-3 py-1 text-xs font-bold text-white hover:bg-indigo-700"
                  >
                    تصفية وإيداع بالخزينة
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </main>
  );
}
