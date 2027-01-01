package com.techtwo.restosystem.domain

import scala.math.BigDecimal.RoundingMode
import java.math.MathContext

enum BcgCategory:
  case STAR, PLOWHORSE, PUZZLE, DOG

final case class MenuItemSales(
    itemId: String,
    name: String,
    price: BigDecimal,
    unitFoodCost: BigDecimal,
    unitsSold: Long
)

final case class BcgClassificationItem(
    itemId: String,
    name: String,
    unitMargin: BigDecimal,
    totalContributionMargin: BigDecimal,
    popularityShare: BigDecimal,
    category: BcgCategory,
    recommendationAr: String
)

final case class BcgMatrixReport(
    averageWeightedMargin: BigDecimal,
    popularityThreshold: BigDecimal,
    totalUnitsSold: Long,
    items: List[BcgClassificationItem]
)

object BcgMatrixClassifier:
  private val DefaultPopularityFactor = BigDecimal("0.70")

  private def recommendationFor(cat: BcgCategory): String = cat match
    case BcgCategory.STAR => "الحفاظ على الجودة والثبات في السعر مع إبراز الصنف في القائمة."
    case BcgCategory.PLOWHORSE => "مراجعة التسعير أو تقليل تكلفة الوصفة تدريجياً لرفع الهامش."
    case BcgCategory.PUZZLE => "تعزيز الترويج والعرض في نقطة البيع لزيادة الطلب."
    case BcgCategory.DOG => "مراجعة الصنف أو النظر في استبداله/حذفه من القائمة."

  /**
   * تصنيف أصناف المنيو وفق منهجية Kasavana & Smith باستخدام BigDecimal حصراً.
   */
  def classify(
      items: List[MenuItemSales],
      popularityFactor: BigDecimal = DefaultPopularityFactor
  ): BcgMatrixReport =
    if items.isEmpty then
      return BcgMatrixReport(
        averageWeightedMargin = BigDecimal("0.00"),
        popularityThreshold = BigDecimal("0.0000"),
        totalUnitsSold = 0L,
        items = Nil
      )

    val totalUnits = items.map(_.unitsSold.max(0L)).sum
    val countBd = BigDecimal(items.size)
    val popThreshold =
      (BigDecimal(1) / countBd * popularityFactor).setScale(4, RoundingMode.HALF_UP)

    if totalUnits == 0L then
      val zeroItems = items.map { it =>
        val unitMargin = (it.price - it.unitFoodCost).setScale(2, RoundingMode.HALF_UP)
        BcgClassificationItem(
          itemId = it.itemId,
          name = it.name,
          unitMargin = unitMargin,
          totalContributionMargin = BigDecimal("0.00"),
          popularityShare = BigDecimal("0.0000"),
          category = BcgCategory.DOG,
          recommendationAr = recommendationFor(BcgCategory.DOG)
        )
      }
      return BcgMatrixReport(
        averageWeightedMargin = BigDecimal("0.00"),
        popularityThreshold = popThreshold,
        totalUnitsSold = 0L,
        items = zeroItems
      )

    val totalUnitsBd = BigDecimal(totalUnits)
    val enriched = items.map { it =>
      val qty = it.unitsSold.max(0L)
      val unitMargin = (it.price - it.unitFoodCost).setScale(2, RoundingMode.HALF_UP)
      val totalMargin = (unitMargin * BigDecimal(qty)).setScale(2, RoundingMode.HALF_UP)
      val share = (BigDecimal(qty) / totalUnitsBd).setScale(4, RoundingMode.HALF_UP)
      (it, unitMargin, totalMargin, share)
    }

    val sumTotalMargin = enriched.map(_._3).sum
    val avgWeightedMargin = (sumTotalMargin / totalUnitsBd).setScale(2, RoundingMode.HALF_UP)

    val classified = enriched.map { case (it, unitMargin, totalMargin, share) =>
      val highProfit = unitMargin >= avgWeightedMargin
      val highPop = share >= popThreshold
      val cat = (highProfit, highPop) match
        case (true, true) => BcgCategory.STAR
        case (false, true) => BcgCategory.PLOWHORSE
        case (true, false) => BcgCategory.PUZZLE
        case (false, false) => BcgCategory.DOG
      BcgClassificationItem(
        itemId = it.itemId,
        name = it.name,
        unitMargin = unitMargin,
        totalContributionMargin = totalMargin,
        popularityShare = share,
        category = cat,
        recommendationAr = recommendationFor(cat)
      )
    }

    BcgMatrixReport(
      averageWeightedMargin = avgWeightedMargin,
      popularityThreshold = popThreshold,
      totalUnitsSold = totalUnits,
      items = classified
    )
