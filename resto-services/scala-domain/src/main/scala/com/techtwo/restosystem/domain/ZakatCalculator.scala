package com.techtwo.restosystem.domain

import scala.math.BigDecimal.RoundingMode

final case class ZakatInput(
    cashBalance: BigDecimal,
    bankBalance: BigDecimal,
    receivables: BigDecimal,
    inventoryValue: BigDecimal,
    deductibleLiabilities: BigDecimal,
    goldPricePerGramLyd: BigDecimal,
    nisabGoldGrams: BigDecimal = BigDecimal(85),
    zakatRate: BigDecimal = BigDecimal("0.025"),
    currency: String = "LYD"
)

final case class ZakatResult(
    grossZakatableAssets: BigDecimal,
    deductibleLiabilities: BigDecimal,
    netZakatableBase: BigDecimal,
    nisabValue: BigDecimal,
    zakatRate: BigDecimal,
    isDue: Boolean,
    zakatAmount: BigDecimal,
    currency: String,
    assumptions: List[String]
)

object ZakatCalculator:
  private def roundMoney(v: BigDecimal): BigDecimal =
    v.setScale(2, RoundingMode.HALF_UP)

  def calculate(input: ZakatInput): Either[String, ZakatResult] =
    val nonNegativeChecks = List(
      "cashBalance" -> input.cashBalance,
      "bankBalance" -> input.bankBalance,
      "receivables" -> input.receivables,
      "inventoryValue" -> input.inventoryValue,
      "deductibleLiabilities" -> input.deductibleLiabilities,
      "nisabGoldGrams" -> input.nisabGoldGrams,
      "zakatRate" -> input.zakatRate
    )
    nonNegativeChecks.find(_._2 < BigDecimal(0)) match
      case Some((name, _)) =>
        Left(s"القيمة '$name' لا يمكن أن تكون سالبة.")
      case None if input.goldPricePerGramLyd <= BigDecimal(0) =>
        Left("سعر جرام الذهب يجب أن يكون أكبر من الصفر.")
      case None if input.nisabGoldGrams <= BigDecimal(0) =>
        Left("عدد جرامات النصاب يجب أن يكون أكبر من الصفر.")
      case None =>
        val gross = roundMoney(
          input.cashBalance + input.bankBalance + input.receivables + input.inventoryValue
        )
        val rawNet = gross - input.deductibleLiabilities
        val netBase = if rawNet > BigDecimal(0) then roundMoney(rawNet) else BigDecimal("0.00")
        val nisab = roundMoney(input.goldPricePerGramLyd * input.nisabGoldGrams)
        val isDue = netBase >= nisab
        val amount = if isDue then roundMoney(netBase * input.zakatRate) else BigDecimal("0.00")
        val assumptions = List(
          s"العملة المعتمدة: ${input.currency}",
          s"النصاب محسوب على أساس ${input.nisabGoldGrams} جرام ذهب بسعر ${input.goldPricePerGramLyd} ${input.currency}/جرام",
          s"نسبة الزكاة المطبّقة: ${input.zakatRate} (0.025 للحول الهجري، قابلة للضبط للحول الميلادي)"
        )
        Right(
          ZakatResult(
            grossZakatableAssets = gross,
            deductibleLiabilities = roundMoney(input.deductibleLiabilities),
            netZakatableBase = netBase,
            nisabValue = nisab,
            zakatRate = input.zakatRate,
            isDue = isDue,
            zakatAmount = amount,
            currency = input.currency,
            assumptions = assumptions
          )
        )
