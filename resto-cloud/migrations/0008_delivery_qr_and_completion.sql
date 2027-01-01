ALTER TABLE delivery_assignments
    ADD COLUMN IF NOT EXISTS pickup_qr_nonce UUID NOT NULL DEFAULT gen_random_uuid(),
    ADD COLUMN IF NOT EXISTS pickup_qr_key_version INT NOT NULL DEFAULT 1 CHECK (pickup_qr_key_version >= 1),
    ADD COLUMN IF NOT EXISTS pickup_qr_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS pickup_qr_consumed_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS pickup_qr_failed_attempts INT NOT NULL DEFAULT 0 CHECK (pickup_qr_failed_attempts >= 0),
    ADD COLUMN IF NOT EXISTS pickup_qr_locked BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS loyalty_idempotency_key UUID,
    ADD COLUMN IF NOT EXISTS loyalty_emitted_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS customer_id UUID,
    ADD COLUMN IF NOT EXISTS default_settlement_mode VARCHAR(25) NOT NULL DEFAULT 'GROSS_COD'
        CHECK (default_settlement_mode IN ('GROSS_COD', 'NET_AFTER_COMMISSION')),
    ADD COLUMN IF NOT EXISTS delivery_completion_note TEXT;

-- فهرس جزئي لاستعادة أحداث الولاء غير المرسلة بعد الأعطال
CREATE INDEX IF NOT EXISTS idx_delivery_pending_loyalty
    ON delivery_assignments (tenant_id, delivered_at)
    WHERE status = 'DELIVERED' AND loyalty_emitted_at IS NULL;
