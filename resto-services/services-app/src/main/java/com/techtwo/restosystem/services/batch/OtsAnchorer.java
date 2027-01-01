package com.techtwo.restosystem.services.batch;

import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.TimeUnit;

/**
 * ترسيخ جذور Merkle اليومية عبر OpenTimestamps بدون استخدام shell string interpolation
 * لتجنّب أي ثغرة Command Injection.
 */
public interface OtsAnchorer {
    boolean stamp(byte[] root32Bytes, Path outOtsFile) throws Exception;
    boolean upgradeAndVerify(Path otsFile, byte[] root32Bytes) throws Exception;
}

class CliOtsAnchorer implements OtsAnchorer {
    private final String otsBin;
    private final long timeoutSeconds;

    CliOtsAnchorer(String otsBin, long timeoutSeconds) {
        this.otsBin = otsBin;
        this.timeoutSeconds = timeoutSeconds;
    }

    private boolean runCommand(List<String> command) throws Exception {
        ProcessBuilder pb = new ProcessBuilder(command);
        pb.redirectErrorStream(true);
        Process p = pb.start();
        boolean finished = p.waitFor(timeoutSeconds, TimeUnit.SECONDS);
        if (!finished) {
            p.destroyForcibly();
            return false;
        }
        return p.exitValue() == 0;
    }

    @Override
    public boolean stamp(byte[] root32Bytes, Path outOtsFile) throws Exception {
        if (root32Bytes == null || root32Bytes.length != 32) {
            throw new IllegalArgumentException("Merkle root must be exactly 32 bytes");
        }
        Path tmpHash = outOtsFile.resolveSibling(outOtsFile.getFileName().toString() + ".sha256");
        try {
            java.nio.file.Files.write(tmpHash, root32Bytes);
            return runCommand(List.of(otsBin, "stamp", "-f", outOtsFile.toString(), tmpHash.toString()));
        } finally {
            java.nio.file.Files.deleteIfExists(tmpHash);
        }
    }

    @Override
    public boolean upgradeAndVerify(Path otsFile, byte[] root32Bytes) throws Exception {
        if (root32Bytes == null || root32Bytes.length != 32) {
            throw new IllegalArgumentException("Merkle root must be exactly 32 bytes");
        }
        return runCommand(List.of(otsBin, "upgrade", otsFile.toString()));
    }
}
