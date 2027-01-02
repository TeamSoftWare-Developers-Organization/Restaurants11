"use client";

import { useEffect, useState } from "react";
import {
  SUPERDEV_APPROVE_TRANSFER_MUTATION,
  SUPERDEV_PENDING_TRANSFERS_QUERY,
  SUPERDEV_RECORD_CASH_MUTATION,
  graphqlRequest,
} from "@/lib/graphqlClient";

interface BankTransfer {
  id: string;
  tenantName: string;
  amount: number;
  receiptPresignedUrl: string;
  submittedAtUtc: string;
  status: string;
}

export function SuperDevCloudPanel() {
  const isDemo = process.env.NEXT_PUBLIC_DEMO_MODE === "true";
  const [transfers, setTransfers] = useState<BankTransfer[]>([]);
  const [tenantId, setTenantId] = useState("");
  const [cashAmount, setCashAmount] = useState("");
  const [notes, setNotes] = useState("");
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (isDemo) return;
    graphqlRequest<{ pendingBankTransfers: BankTransfer[] }>(SUPERDEV_PENDING_TRANSFERS_QUERY)
      .then((res) => setTransfers(res.pendingBankTransfers || []))
      .catch(() => {});
  }, [isDemo]);

  if (isDemo) {
    return null;
  }

  const approveTransfer = async (transferId: string) => {
    await graphqlRequest(SUPERDEV_APPROVE_TRANSFER_MUTATION, { transferId });
    setTransfers((prev) => prev.filter((t) => t.id !== transferId));
    setNotice(`تم اعتماد الحوالة ${transferId} وتفعيل الاشتراك.`);
  };

  const recordCash = async (e: React.FormEvent) => {
    e.preventDefault();
    await graphqlRequest(SUPERDEV_RECORD_CASH_MUTATION, {
      tenantId,
      amount: Number(cashAmount),
      notes,
    });
    setNotice("تم تسجيل دفعة الكاش وإصدار الإيصال.");
    setTenantId("");
    setCashAmount("");
    setNotes("");
  };

  return (
    <section className="space-y-6 rounded border p-5">
      <h2 className="text-xl font-bold">مراجعة الحوالات البنكية وتسجيل الكاش (SuperDev)</h2>
      {notice && <div className="rounded bg-emerald-50 p-3 text-sm text-emerald-800">{notice}</div>}

      <div className="space-y-2">
        {transfers.map((t) => (
          <div key={t.id} className="flex items-center justify-between rounded border p-3 text-sm">
            <div>
              <p className="font-bold">{t.tenantName} — {t.amount}</p>
              <a href={t.receiptPresignedUrl} target="_blank" rel="noreferrer" className="text-indigo-600 underline">
                عرض إشعار الحوالة (Presigned R2)
              </a>
            </div>
            <button
              type="button"
              onClick={() => approveTransfer(t.id)}
              className="rounded bg-emerald-600 px-3 py-1 text-white font-bold"
            >
              اعتماد وتفعيل
            </button>
          </div>
        ))}
      </div>

      <form onSubmit={recordCash} className="grid gap-3 border-t pt-4 sm:grid-cols-3">
        <input
          value={tenantId}
          onChange={(e) => setTenantId(e.target.value)}
          placeholder="معرّف العميل (Tenant ID)"
          required
          className="rounded border px-3 py-2 text-sm"
        />
        <input
          type="number"
          value={cashAmount}
          onChange={(e) => setCashAmount(e.target.value)}
          placeholder="المبلغ نقداً"
          required
          className="rounded border px-3 py-2 text-sm"
        />
        <input
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          placeholder="ملاحظات السند"
          className="rounded border px-3 py-2 text-sm"
        />
        <button type="submit" className="rounded bg-slate-900 px-4 py-2 text-sm font-bold text-white sm:col-span-3">
          تسجيل دفعة كاش
        </button>
      </form>
    </section>
  );
}
