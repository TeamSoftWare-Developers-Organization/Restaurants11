package com.techtwo.restosystem.services.batch;

import java.nio.file.Path;

public interface R2ProofStorage {
    /** رفع ملف `.ots` إلى bucket خاص وإرجاع مفتاح الكائن `ots/{tenant_id}/{anchor_date}.ots`. */
    String uploadOtsProof(String tenantId, String anchorDate, Path otsFile) throws Exception;
}

/**
 * تنسيق مسار إثبات OpenTimestamps الموحّد في R2.
 */
final class MerkleAnchorCoordinator {
    private final OtsAnchorer anchorer;
    private final R2ProofStorage storage;

    MerkleAnchorCoordinator(OtsAnchorer anchorer, R2ProofStorage storage) {
        this.anchorer = anchorer;
        this.storage = storage;
    }

    record AnchorOutcome(String status, String r2Key, String message) {}

    /**
     * دورة الحالة المتوافقة مع قيد CHECK في هجرة 0004:
     * - بعد `ots stamp` والرفع إلى R2 -> تبقى `PENDING` مع حفظ `ots_r2_key`.
     * - لا تتحول إلى `ANCHORED` إلا بعد نجاح `upgradeAndVerify`.
     * - عند اختلاف الجذر عن Rust -> يوقف الترسيخ فوراً دون طمس البيانات.
     */
    AnchorOutcome anchorIfMatching(
            String tenantId,
            String anchorDate,
            String rustStoredRootHex,
            String recomputedRootHex,
            byte[] root32Bytes,
            Path tempOtsFile
    ) {
        if (rustStoredRootHex == null || !rustStoredRootHex.equalsIgnoreCase(recomputedRootHex)) {
            return new AnchorOutcome("FAILED", null, "merkle_root_mismatch");
        }
        try {
            if (!anchorer.stamp(root32Bytes, tempOtsFile)) {
                return new AnchorOutcome("FAILED", null, "ots_stamp_failed");
            }
            String r2Key = storage.uploadOtsProof(tenantId, anchorDate, tempOtsFile);
            if (anchorer.upgradeAndVerify(tempOtsFile, root32Bytes)) {
                return new AnchorOutcome("ANCHORED", r2Key, "anchored");
            }
            return new AnchorOutcome("PENDING", r2Key, "stamped_awaiting_bitcoin_confirmation");
        } catch (Exception ex) {
            return new AnchorOutcome("FAILED", null, "anchoring_error");
        }
    }
}
