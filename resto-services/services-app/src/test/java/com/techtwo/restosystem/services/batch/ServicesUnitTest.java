package com.techtwo.restosystem.services.batch;

import com.techtwo.restosystem.services.ai.ExecutiveBriefService;
import com.techtwo.restosystem.services.security.InternalJwtAuthFilter;
import io.jsonwebtoken.Jwts;
import io.jsonwebtoken.security.Keys;
import org.junit.jupiter.api.Test;
import org.springframework.mock.web.MockFilterChain;
import org.springframework.mock.web.MockHttpServletRequest;
import org.springframework.mock.web.MockHttpServletResponse;

import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.time.Instant;
import java.util.Date;

import static org.junit.jupiter.api.Assertions.*;

class ServicesUnitTest {
    private static final String SECRET = "0123456789abcdef0123456789abcdef_strong_secret";

    private String makeAccessToken(String role, boolean isSuperdev) {
        return Jwts.builder()
                .subject("user-1")
                .claim("tenant_id", "tenant-1")
                .claim("role", role)
                .claim("is_superdev", isSuperdev)
                .claim("token_type", "access")
                .expiration(Date.from(Instant.now().plusSeconds(3600)))
                .signWith(Keys.hmacShaKeyFor(SECRET.getBytes(StandardCharsets.UTF_8)))
                .compact();
    }

    @Test
    void otsLifecycleTransitionsAndStopsOnMismatch() {
        OtsAnchorer pendingAnchorer = new OtsAnchorer() {
            @Override public boolean stamp(byte[] root, Path out) { return true; }
            @Override public boolean upgradeAndVerify(Path ots, byte[] root) { return false; }
        };
        OtsAnchorer confirmedAnchorer = new OtsAnchorer() {
            @Override public boolean stamp(byte[] root, Path out) { return true; }
            @Override public boolean upgradeAndVerify(Path ots, byte[] root) { return true; }
        };
        R2ProofStorage storage = (t, d, f) -> "ots/" + t + "/" + d + ".ots";

        var c1 = new MerkleAnchorCoordinator(pendingAnchorer, storage);
        var mismatch = c1.anchorIfMatching("t1", "2027-01-01", "aaaa", "bbbb", new byte[32], Path.of("a.ots"));
        assertEquals("FAILED", mismatch.status());
        assertNull(mismatch.r2Key());

        var pending = c1.anchorIfMatching("t1", "2027-01-01", "aaaa", "aaaa", new byte[32], Path.of("a.ots"));
        assertEquals("PENDING", pending.status());
        assertEquals("ots/t1/2027-01-01.ots", pending.r2Key());

        var c2 = new MerkleAnchorCoordinator(confirmedAnchorer, storage);
        var anchored = c2.anchorIfMatching("t1", "2027-01-01", "aaaa", "aaaa", new byte[32], Path.of("a.ots"));
        assertEquals("ANCHORED", anchored.status());
    }

    @Test
    void springAiFailsClosedWithoutCloudApiKey() {
        var metrics = new ExecutiveBriefService.AggregateMetrics(3, 2, 1, 1, "500.00", "25.00");
        assertThrows(IllegalStateException.class,
                () -> new ExecutiveBriefService("openai", "", "").generateBrief(metrics));
        assertThrows(IllegalStateException.class,
                () -> new ExecutiveBriefService("gemini", "", "").generateBrief(metrics));
        var ollama = new ExecutiveBriefService("ollama", "", "").generateBrief(metrics);
        assertFalse(ollama.cloudUsed());
    }

    @Test
    void internalJwtFilterEnforces401And403AndSuperdevOnBatch() throws Exception {
        var filter = new InternalJwtAuthFilter(SECRET);

        var noAuth = new MockHttpServletRequest("POST", "/internal/analytics/zakat");
        var res1 = new MockHttpServletResponse();
        filter.doFilter(noAuth, res1, new MockFilterChain());
        assertEquals(401, res1.getStatus());

        var cashierReq = new MockHttpServletRequest("POST", "/internal/analytics/zakat");
        cashierReq.addHeader("Authorization", "Bearer " + makeAccessToken("CASHIER", false));
        var res2 = new MockHttpServletResponse();
        filter.doFilter(cashierReq, res2, new MockFilterChain());
        assertEquals(403, res2.getStatus());

        var mgrBatchReq = new MockHttpServletRequest("POST", "/internal/batch/merkle-anchor");
        mgrBatchReq.addHeader("Authorization", "Bearer " + makeAccessToken("MANAGER", false));
        var res3 = new MockHttpServletResponse();
        filter.doFilter(mgrBatchReq, res3, new MockFilterChain());
        assertEquals(403, res3.getStatus());

        var devBatchReq = new MockHttpServletRequest("POST", "/internal/batch/merkle-anchor");
        devBatchReq.addHeader("Authorization", "Bearer " + makeAccessToken("MANAGER", true));
        var res4 = new MockHttpServletResponse();
        filter.doFilter(devBatchReq, res4, new MockFilterChain());
        assertEquals(200, res4.getStatus());
    }
}
