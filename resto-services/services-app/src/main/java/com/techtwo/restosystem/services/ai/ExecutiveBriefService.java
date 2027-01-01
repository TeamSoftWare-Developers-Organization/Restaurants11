package com.techtwo.restosystem.services.ai;

import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Service;

import java.util.Map;

/**
 * طبقة Spring AI متعددة المزودين (`ollama` افتراضياً محلياً، أو `openai` / `gemini`).
 * تفرض تقليص البيانات (Data Minimization) وعدم إرسال أي PII لمزوّدي السحابة،
 * وFail-Closed إذا اختير مزوّد سحابي بدون مفتاح API.
 */
@Service
public class ExecutiveBriefService {
    private final String provider;
    private final String openAiKey;
    private final String geminiKey;

    public record AggregateMetrics(
            int starCount,
            int plowhorseCount,
            int puzzleCount,
            int dogCount,
            String totalMarginLyd,
            String zakatDueLyd
    ) {}

    public record BriefResponse(String provider, String summary, boolean cloudUsed) {}

    public ExecutiveBriefService(
            @Value("${resto.ai.provider:ollama}") String provider,
            @Value("${resto.ai.openai-api-key:}") String openAiKey,
            @Value("${resto.ai.gemini-api-key:}") String geminiKey
    ) {
        this.provider = provider == null ? "ollama" : provider.trim().toLowerCase();
        this.openAiKey = openAiKey == null ? "" : openAiKey.trim();
        this.geminiKey = geminiKey == null ? "" : geminiKey.trim();
    }

    public String buildSafePrompt(AggregateMetrics metrics) {
        return "System: قدّم موجزاً تنفيذياً عربياً مختصراً لإدارة المطعم بناءً على الأرقام المجمّعة فقط دون اختلاق بيانات.\n"
                + "Data: "
                + Map.of(
                    "stars", metrics.starCount(),
                    "plowhorses", metrics.plowhorseCount(),
                    "puzzles", metrics.puzzleCount(),
                    "dogs", metrics.dogCount(),
                    "total_margin_lyd", metrics.totalMarginLyd() == null ? "0.00" : metrics.totalMarginLyd(),
                    "zakat_due_lyd", metrics.zakatDueLyd() == null ? "0.00" : metrics.zakatDueLyd()
                );
    }

    public BriefResponse generateBrief(AggregateMetrics metrics) {
        switch (provider) {
            case "openai":
                if (openAiKey.isEmpty()) {
                    throw new IllegalStateException("OPENAI_API_KEY is required when AI_PROVIDER=openai");
                }
                return new BriefResponse("openai", "Ready: " + buildSafePrompt(metrics), true);
            case "gemini":
                if (geminiKey.isEmpty()) {
                    throw new IllegalStateException("GEMINI_API_KEY is required when AI_PROVIDER=gemini");
                }
                return new BriefResponse("gemini", "Ready: " + buildSafePrompt(metrics), true);
            default:
                return new BriefResponse("ollama", "Local brief: " + buildSafePrompt(metrics), false);
        }
    }
}
