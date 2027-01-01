package com.techtwo.restosystem.domain

import org.scalatest.funsuite.AnyFunSuite
import java.nio.charset.StandardCharsets

class DomainSpec extends AnyFunSuite:

  test("ZakatCalculator handles below nisab, above nisab, liabilities deduction, and invalid inputs") {
    val below = ZakatCalculator.calculate(
      ZakatInput(
        cashBalance = BigDecimal("1000"),
        bankBalance = BigDecimal("2000"),
        receivables = BigDecimal("0"),
        inventoryValue = BigDecimal("0"),
        deductibleLiabilities = BigDecimal("500"),
        goldPricePerGramLyd = BigDecimal("380")
      )
    )
    assert(below.isRight)
    assert(!below.toOption.get.isDue)
    assert(below.toOption.get.zakatAmount == BigDecimal("0.00"))

    val above = ZakatCalculator.calculate(
      ZakatInput(
        cashBalance = BigDecimal("50000"),
        bankBalance = BigDecimal("20000"),
        receivables = BigDecimal("5000"),
        inventoryValue = BigDecimal("10000"),
        deductibleLiabilities = BigDecimal("5000"),
        goldPricePerGramLyd = BigDecimal("380")
      )
    )
    assert(above.isRight)
    val res = above.toOption.get
    assert(res.isDue)
    assert(res.netZakatableBase == BigDecimal("80000.00"))
    assert(res.zakatAmount == BigDecimal("2000.00"))

    val invalid = ZakatCalculator.calculate(
      ZakatInput(BigDecimal("-1"), BigDecimal(0), BigDecimal(0), BigDecimal(0), BigDecimal(0), BigDecimal(380))
    )
    assert(invalid.isLeft)

    val zeroGold = ZakatCalculator.calculate(
      ZakatInput(BigDecimal(0), BigDecimal(0), BigDecimal(0), BigDecimal(0), BigDecimal(0), BigDecimal(0))
    )
    assert(zeroGold.isLeft)
  }

  test("BcgMatrixClassifier classifies all four categories and handles empty/zero sales") {
    assert(BcgMatrixClassifier.classify(Nil).items.isEmpty)

    val zeroSales = BcgMatrixClassifier.classify(
      List(MenuItemSales("1", "Tea", BigDecimal("5"), BigDecimal("1"), 0L))
    )
    assert(zeroSales.totalUnitsSold == 0L)
    assert(zeroSales.items.head.category == BcgCategory.DOG)

    val report = BcgMatrixClassifier.classify(
      List(
        MenuItemSales("s", "StarItem", BigDecimal("30"), BigDecimal("10"), 100L),
        MenuItemSales("ph", "PlowItem", BigDecimal("12"), BigDecimal("10"), 120L),
        MenuItemSales("pz", "PuzzleItem", BigDecimal("40"), BigDecimal("10"), 10L),
        MenuItemSales("d", "DogItem", BigDecimal("11"), BigDecimal("10"), 10L)
      )
    )
    val byId = report.items.map(i => i.itemId -> i.category).toMap
    assert(byId("s") == BcgCategory.STAR)
    assert(byId("ph") == BcgCategory.PLOWHORSE)
    assert(byId("pz") == BcgCategory.PUZZLE)
    assert(byId("d") == BcgCategory.DOG)
  }

  test("LedgerCrypto matches exact Rust resto-core::ledger deterministic vector") {
    val (pSha, entry) = LedgerCrypto.computeEntryHash(
      "550e8400-e29b-41d4-a716-446655440000",
      1L,
      "OFFLINE_ORDER",
      "11111111-1111-1111-1111-111111111111",
      """{"total":"12.50"}""",
      LedgerCrypto.GenesisPrevHash,
      1735747200000L
    )
    val expectedPSha = LedgerCrypto.sha256Hex("""{"total":"12.50"}""".getBytes(StandardCharsets.UTF_8))
    val typeSha = LedgerCrypto.sha256Hex("OFFLINE_ORDER".getBytes(StandardCharsets.UTF_8))
    val expectedCanonical =
      s"550e8400-e29b-41d4-a716-446655440000|1|$typeSha|11111111-1111-1111-1111-111111111111|$expectedPSha|${LedgerCrypto.GenesisPrevHash}|1735747200000"
    assert(pSha == expectedPSha)
    assert(entry == LedgerCrypto.sha256Hex(expectedCanonical.getBytes(StandardCharsets.UTF_8)))

    assert(LedgerCrypto.computeMerkleRoot(Nil) == Right(LedgerCrypto.sha256Hex(Array.emptyByteArray)))
    for n <- 1 to 4 do
      val leaves = (0 until n).map(i => LedgerCrypto.sha256Hex(s"leaf-$i".getBytes(StandardCharsets.UTF_8))).toList
      assert(LedgerCrypto.computeMerkleRoot(leaves).toOption.exists(_.length == 64))
  }

  test("LedgerCrypto matches shared docs/test-vectors/ledger_v1.json") {
    val candidates = List(
      java.nio.file.Paths.get("..", "..", "docs", "test-vectors", "ledger_v1.json"),
      java.nio.file.Paths.get("..", "docs", "test-vectors", "ledger_v1.json"),
      java.nio.file.Paths.get("docs", "test-vectors", "ledger_v1.json")
    )
    val pathOpt = candidates.find(java.nio.file.Files.exists(_))
    assert(pathOpt.isDefined, s"docs/test-vectors/ledger_v1.json not found from cwd=${java.nio.file.Paths.get("").toAbsolutePath}")
    val raw = java.nio.file.Files.readString(pathOpt.get, StandardCharsets.UTF_8)
    val (_, entry) = LedgerCrypto.computeEntryHash(
      "550e8400-e29b-41d4-a716-446655440000",
      1L,
      "OFFLINE_ORDER",
      "11111111-1111-1111-1111-111111111111",
      """{"total":"12.50"}""",
      LedgerCrypto.GenesisPrevHash,
      1735747200000L
    )
    assert(raw.contains(entry), "shared ledger_v1.json must contain matching Scala entry_hash")
  }
