package com.techtwo.restosystem.services.web;

import com.techtwo.restosystem.domain.*;
import com.techtwo.restosystem.services.ai.ExecutiveBriefService;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;
import scala.jdk.javaapi.CollectionConverters;

import java.math.BigDecimal;
import java.util.List;
import java.util.Map;

@RestController
@RequestMapping("/internal")
public class InternalAnalyticsController {
    private final ExecutiveBriefService briefService;

    public InternalAnalyticsController(ExecutiveBriefService briefService) {
        this.briefService = briefService;
    }

    public record ZakatReq(
            BigDecimal cashBalance,
            BigDecimal bankBalance,
            BigDecimal receivables,
            BigDecimal inventoryValue,
            BigDecimal deductibleLiabilities,
            BigDecimal goldPricePerGramLyd,
            BigDecimal nisabGoldGrams,
            BigDecimal zakatRate,
            String currency
    ) {}

    public record BcgItemReq(String itemId, String name, BigDecimal price, BigDecimal unitFoodCost, long unitsSold) {}

    @PostMapping("/analytics/zakat")
    public ResponseEntity<?> calculateZakat(@RequestBody ZakatReq req) {
        var input = new ZakatInput(
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.cashBalance()),
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.bankBalance()),
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.receivables()),
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.inventoryValue()),
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.deductibleLiabilities()),
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.goldPricePerGramLyd()),
                req.nisabGoldGrams() == null
                        ? scala.math.BigDecimal.javaBigDecimal2bigDecimal(BigDecimal.valueOf(85))
                        : scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.nisabGoldGrams()),
                req.zakatRate() == null
                        ? scala.math.BigDecimal.javaBigDecimal2bigDecimal(new BigDecimal("0.025"))
                        : scala.math.BigDecimal.javaBigDecimal2bigDecimal(req.zakatRate()),
                req.currency() == null ? "LYD" : req.currency()
        );
        var either = ZakatCalculator.calculate(input);
        if (either.isLeft()) {
            return ResponseEntity.badRequest().body(Map.of("error", either.swap().toOption().get()));
        }
        var r = either.toOption().get();
        return ResponseEntity.ok(Map.of(
                "netZakatableBase", r.netZakatableBase().bigDecimal(),
                "nisabValue", r.nisabValue().bigDecimal(),
                "isDue", r.isDue(),
                "zakatAmount", r.zakatAmount().bigDecimal(),
                "currency", r.currency(),
                "assumptions", CollectionConverters.asJava(r.assumptions())
        ));
    }

    @PostMapping("/analytics/bcg-matrix")
    public ResponseEntity<?> classifyBcg(@RequestBody List<BcgItemReq> items) {
        var scalaItems = CollectionConverters.asScala(
                items.stream()
                        .map(i -> new MenuItemSales(
                                i.itemId(),
                                i.name(),
                                scala.math.BigDecimal.javaBigDecimal2bigDecimal(i.price()),
                                scala.math.BigDecimal.javaBigDecimal2bigDecimal(i.unitFoodCost()),
                                i.unitsSold()
                        ))
                        .toList()
        ).toList();
        var report = BcgMatrixClassifier.classify(
                scalaItems,
                scala.math.BigDecimal.javaBigDecimal2bigDecimal(new BigDecimal("0.70"))
        );
        var outItems = CollectionConverters.asJava(report.items()).stream()
                .map(x -> Map.of(
                        "itemId", x.itemId(),
                        "name", x.name(),
                        "unitMargin", x.unitMargin().bigDecimal(),
                        "totalContributionMargin", x.totalContributionMargin().bigDecimal(),
                        "popularityShare", x.popularityShare().bigDecimal(),
                        "category", x.category().toString(),
                        "recommendationAr", x.recommendationAr()
                ))
                .toList();
        return ResponseEntity.ok(Map.of(
                "averageWeightedMargin", report.averageWeightedMargin().bigDecimal(),
                "popularityThreshold", report.popularityThreshold().bigDecimal(),
                "totalUnitsSold", report.totalUnitsSold(),
                "items", outItems
        ));
    }

    @PostMapping("/ai/executive-brief")
    public ResponseEntity<?> executiveBrief(@RequestBody ExecutiveBriefService.AggregateMetrics metrics) {
        return ResponseEntity.ok(briefService.generateBrief(metrics));
    }
}
