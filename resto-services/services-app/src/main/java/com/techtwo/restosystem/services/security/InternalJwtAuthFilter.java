package com.techtwo.restosystem.services.security;

import io.jsonwebtoken.Claims;
import io.jsonwebtoken.Jwts;
import io.jsonwebtoken.security.Keys;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;

import javax.crypto.SecretKey;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

/**
 * فلتر مصادقة JWT لمسارات `/internal/**` متوافق 100% مع بنية Claims في `resto-cloud` (#12).
 */
@Component
public class InternalJwtAuthFilter extends OncePerRequestFilter {
    public static final String ATTR_USER = "RESTO_AUTH_USER";
    private final String jwtSecret;

    public record AuthUser(String sub, String tenantId, String role, boolean isSuperdev) {
        public boolean isManagerOrSuperdev() {
            return isSuperdev || "MANAGER".equalsIgnoreCase(role);
        }
    }

    public InternalJwtAuthFilter(@Value("${resto.jwt.secret:}") String jwtSecret) {
        this.jwtSecret = jwtSecret == null ? "" : jwtSecret.trim();
    }

    @Override
    protected boolean shouldNotFilter(HttpServletRequest request) {
        String path = request.getRequestURI();
        return path == null || !path.startsWith("/internal/");
    }

    @Override
    protected void doFilterInternal(
            HttpServletRequest request,
            HttpServletResponse response,
            FilterChain filterChain
    ) throws ServletException, IOException {
        if (jwtSecret.length() < 32) {
            response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
            response.setContentType("application/json;charset=UTF-8");
            response.getWriter().write("{\"error\":\"JWT secret not configured\"}");
            return;
        }

        String header = request.getHeader("Authorization");
        if (header == null || !header.startsWith("Bearer ")) {
            response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
            response.setContentType("application/json;charset=UTF-8");
            response.getWriter().write("{\"error\":\"Unauthorized\"}");
            return;
        }

        String token = header.substring("Bearer ".length()).trim();
        try {
            SecretKey key = Keys.hmacShaKeyFor(jwtSecret.getBytes(StandardCharsets.UTF_8));
            Claims claims = Jwts.parser()
                    .verifyWith(key)
                    .build()
                    .parseSignedClaims(token)
                    .getPayload();

            String tokenType = claims.get("token_type", String.class);
            if (!"access".equalsIgnoreCase(tokenType)) {
                response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
                return;
            }

            String tenantId = claims.get("tenant_id", String.class);
            String role = claims.get("role", String.class);
            Boolean isSuperdev = claims.get("is_superdev", Boolean.class);
            AuthUser user = new AuthUser(
                    claims.getSubject(),
                    tenantId == null ? "" : tenantId,
                    role == null ? "" : role,
                    Boolean.TRUE.equals(isSuperdev)
            );

            String path = request.getRequestURI();
            if (path.startsWith("/internal/batch/")) {
                if (!user.isSuperdev()) {
                    response.setStatus(HttpServletResponse.SC_FORBIDDEN);
                    return;
                }
            } else if (!user.isManagerOrSuperdev()) {
                response.setStatus(HttpServletResponse.SC_FORBIDDEN);
                return;
            }

            request.setAttribute(ATTR_USER, user);
            filterChain.doFilter(request, response);
        } catch (Exception ex) {
            response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
            response.setContentType("application/json;charset=UTF-8");
            response.getWriter().write("{\"error\":\"Invalid token\"}");
        }
    }
}
