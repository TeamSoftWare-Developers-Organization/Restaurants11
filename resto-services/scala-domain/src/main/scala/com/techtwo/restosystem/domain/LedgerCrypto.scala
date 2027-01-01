package com.techtwo.restosystem.domain

import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.HexFormat

/**
 * متوافق 100% حرفياً مع `resto-cloud/crates/resto-core/src/ledger.rs` (المهمة #14).
 */
object LedgerCrypto:
  val GenesisPrevHash: String = "0" * 64
  private val Hex = HexFormat.of()

  def sha256Bytes(data: Array[Byte]): Array[Byte] =
    MessageDigest.getInstance("SHA-256").digest(data)

  def sha256Hex(data: Array[Byte]): String =
    Hex.formatHex(sha256Bytes(data))

  def computeEntryHash(
      tenantId: String,
      seqNo: Long,
      entityType: String,
      entityId: String,
      payloadCanonicalJson: String,
      prevHashHex: String,
      entryEpochMs: Long
  ): (String, String) =
    val typeSha = sha256Hex(entityType.trim.getBytes(StandardCharsets.UTF_8))
    val payloadSha = sha256Hex(payloadCanonicalJson.getBytes(StandardCharsets.UTF_8))
    val canonical =
      s"${tenantId.trim}|$seqNo|$typeSha|${entityId.trim}|$payloadSha|${prevHashHex.trim.toLowerCase}|$entryEpochMs"
    val entryHash = sha256Hex(canonical.getBytes(StandardCharsets.UTF_8))
    (payloadSha, entryHash)

  def auditSigningMessage(
      tenantId: String,
      seqNo: Long,
      entryHashHex: String,
      prevHashHex: String
  ): String =
    s"RESTOERP_AUDIT_V1:${tenantId.trim}:$seqNo:${entryHashHex.trim.toLowerCase}:${prevHashHex.trim.toLowerCase}"

  def merkleSigningMessage(
      tenantId: String,
      anchorDate: String,
      firstSeq: Long,
      lastSeq: Long,
      entryCount: Int,
      merkleRootHex: String
  ): String =
    s"RESTOERP_MERKLE_V1:${tenantId.trim}:${anchorDate.trim}:$firstSeq:$lastSeq:$entryCount:${merkleRootHex.trim.toLowerCase}"

  private def hashLeaf(raw32: Array[Byte]): Array[Byte] =
    val md = MessageDigest.getInstance("SHA-256")
    md.update(0x00.toByte)
    md.update(raw32)
    md.digest()

  private def hashNode(left: Array[Byte], right: Array[Byte]): Array[Byte] =
    val md = MessageDigest.getInstance("SHA-256")
    md.update(0x01.toByte)
    md.update(left)
    md.update(right)
    md.digest()

  def computeMerkleRoot(entryHashesHex: List[String]): Either[String, String] =
    if entryHashesHex.isEmpty then return Right(sha256Hex(Array.emptyByteArray))

    val parsedLeaves = entryHashesHex.map { h =>
      try
        val raw = Hex.parseHex(h.trim.toLowerCase)
        if raw.length == 32 then Right(hashLeaf(raw))
        else Left(s"Invalid hash length: ${raw.length}")
      catch case _: IllegalArgumentException => Left(s"Invalid hex hash: $h")
    }

    parsedLeaves.collectFirst { case Left(err) => err } match
      case Some(err) => Left(err)
      case None =>
        var level = parsedLeaves.collect { case Right(bytes) => bytes }.toVector
        while level.size > 1 do
          val next = Vector.newBuilder[Array[Byte]]
          var i = 0
          while i < level.size do
            val left = level(i)
            val right = if i + 1 < level.size then level(i + 1) else left
            next += hashNode(left, right)
            i += 2
          level = next.result()
        Right(Hex.formatHex(level.head))
