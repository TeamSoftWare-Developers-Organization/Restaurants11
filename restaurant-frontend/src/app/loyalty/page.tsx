"use client";

import { useEffect, useState } from "react";
import {
  LOYALTY_SETTINGS_QUERY,
  UPDATE_LOYALTY_SETTINGS_MUTATION,
  graphqlRequest,
} from "@/lib/graphqlClient";

interface LoyaltySettings {
  enabled: boolean;
  pointsPerCurrencyUnit: number;
  redeemRateCurrency: number;
  minRedeemPoints: number;
}

export default function LoyaltyManagementPage() {
  const [settings, setSettings] = useState<LoyaltySettings>({
    enabled: true,
    pointsPerCurrencyUnit: 1,
    redeemRateCurrency: 0.05,
    minRedeemPoints: 100,
  });
  const [savedMsg, setSavedMsg] = useState<string | null>(null);

  useEffect(() => {
    graphqlRequest<{ loyaltySettings: LoyaltySettings }>(LOYALTY_SETTINGS_QUERY)
      .then((res) => {
        if (res.loyaltySettings) setSettings(res.loyaltySettings);
      })
      .catch(() => {});
  }, []);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavedMsg(null);
    await graphqlRequest(UPDATE_LOYALTY_SETTINGS_MUTATION, { ...settings });
    setSavedMsg("تم حفظ إعدادات برنامج الولاء عبر Async-GraphQL بنجاح.");
  };

  return (
    <main className="mx-auto max-w-2xl p-6 space-y-6">
      <h1 className="text-2xl font-bold">إدارة برنامج الولاء والنقاط</h1>
      {savedMsg && <div className="rounded bg-emerald-50 p-3 text-sm text-emerald-800">{savedMsg}</div>}
      <form onSubmit={handleSave} className="space-y-4 rounded border p-5">
        <label className="flex items-center gap-2 text-sm font-medium">
          <input
            type="checkbox"
            checked={settings.enabled}
            onChange={(e) => setSettings({ ...settings, enabled: e.target.checked })}
          />
          تفعيل احتساب نقاط الولاء تلقائياً عند إتمام الطلبات
        </label>
        <div>
          <label className="block text-sm font-medium mb-1">النقاط لكل وحدة عملة</label>
          <input
            type="number"
            step="0.1"
            value={settings.pointsPerCurrencyUnit}
            onChange={(e) => setSettings({ ...settings, pointsPerCurrencyUnit: Number(e.target.value) })}
            className="w-full rounded border px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label className="block text-sm font-medium mb-1">قيمة النقطة عند الاستبدال</label>
          <input
            type="number"
            step="0.01"
            value={settings.redeemRateCurrency}
            onChange={(e) => setSettings({ ...settings, redeemRateCurrency: Number(e.target.value) })}
            className="w-full rounded border px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label className="block text-sm font-medium mb-1">الحد الأدنى للاستبدال</label>
          <input
            type="number"
            value={settings.minRedeemPoints}
            onChange={(e) => setSettings({ ...settings, minRedeemPoints: Number(e.target.value) })}
            className="w-full rounded border px-3 py-2 text-sm"
          />
        </div>
        <button type="submit" className="rounded bg-indigo-600 px-4 py-2 text-sm font-bold text-white">
          حفظ إعدادات الولاء
        </button>
      </form>
    </main>
  );
}
