export interface GraphQLResponse<T> {
  data?: T;
  errors?: Array<{ message: string }>;
}

const IS_DEMO = process.env.NEXT_PUBLIC_DEMO_MODE === "true";

function getGraphQLEndpoint(): string {
  if (process.env.NEXT_PUBLIC_GRAPHQL_URL) {
    return process.env.NEXT_PUBLIC_GRAPHQL_URL;
  }
  if (typeof window !== "undefined") {
    return `${window.location.origin}/graphql`;
  }
  return "https://api.restoerp.com/graphql";
}

function getAuthToken(): string | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = localStorage.getItem("auth-storage");
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    return parsed?.state?.token || parsed?.token || null;
  } catch {
    return null;
  }
}

export async function graphqlRequest<T>(
  query: string,
  variables: Record<string, unknown> = {}
): Promise<T> {
  if (IS_DEMO) {
    return resolveDemoGraphQL<T>(query);
  }

  const token = getAuthToken();
  const res = await fetch(getGraphQLEndpoint(), {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: JSON.stringify({ query, variables }),
  });

  if (!res.ok) {
    throw new Error(`GraphQL HTTP ${res.status}`);
  }

  const json = (await res.json()) as GraphQLResponse<T>;
  if (json.errors?.length) {
    throw new Error(json.errors.map((e) => e.message).join(" | "));
  }
  if (!json.data) {
    throw new Error("Empty GraphQL response");
  }
  return json.data;
}

function resolveDemoGraphQL<T>(query: string): T {
  if (query.includes("driverCustodies")) {
    return {
      driverCustodies: [
        {
          driverId: "DRV-01",
          driverName: "أحمد السالم (ديمو)",
          openOrdersCount: 4,
          cashOnHand: 420.0,
          status: "OPEN",
        },
      ],
    } as T;
  }
  if (query.includes("loyaltySettings")) {
    return {
      loyaltySettings: {
        enabled: true,
        pointsPerCurrencyUnit: 1,
        redeemRateCurrency: 0.05,
        minRedeemPoints: 100,
      },
    } as T;
  }
  return { ok: true } as T;
}

export const DRIVER_CUSTODIES_QUERY = `
  query GetDriverCustodies {
    driverCustodies {
      driverId
      driverName
      openOrdersCount
      cashOnHand
      status
    }
  }
`;

export const SETTLE_DRIVER_CUSTODY_MUTATION = `
  mutation SettleDriverCustody($driverId: ID!, $treasuryAmount: Float!, $vaultId: String!) {
    settleDriverCustody(driverId: $driverId, treasuryAmount: $treasuryAmount, vaultId: $vaultId) {
      voucherNumber
      settledAtUtc
      depositedToTreasury
    }
  }
`;

export const LOYALTY_SETTINGS_QUERY = `
  query GetLoyaltySettings {
    loyaltySettings {
      enabled
      pointsPerCurrencyUnit
      redeemRateCurrency
      minRedeemPoints
    }
  }
`;

export const UPDATE_LOYALTY_SETTINGS_MUTATION = `
  mutation UpdateLoyaltySettings($enabled: Boolean!, $pointsPerCurrencyUnit: Float!, $redeemRateCurrency: Float!, $minRedeemPoints: Int!) {
    updateLoyaltySettings(
      enabled: $enabled,
      pointsPerCurrencyUnit: $pointsPerCurrencyUnit,
      redeemRateCurrency: $redeemRateCurrency,
      minRedeemPoints: $minRedeemPoints
    ) {
      enabled
      pointsPerCurrencyUnit
      redeemRateCurrency
      minRedeemPoints
    }
  }
`;

export const SUPERDEV_PENDING_TRANSFERS_QUERY = `
  query GetPendingTransfers {
    pendingBankTransfers {
      id
      tenantName
      amount
      receiptPresignedUrl
      submittedAtUtc
      status
    }
  }
`;

export const SUPERDEV_APPROVE_TRANSFER_MUTATION = `
  mutation ApproveBankTransfer($transferId: ID!) {
    approveBankTransfer(transferId: $transferId) {
      id
      status
      activatedUntilUtc
    }
  }
`;

export const SUPERDEV_RECORD_CASH_MUTATION = `
  mutation RecordCashSubscription($tenantId: ID!, $amount: Float!, $notes: String!) {
    recordCashSubscription(tenantId: $tenantId, amount: $amount, notes: $notes) {
      receiptNumber
      recordedAtUtc
    }
  }
`;
