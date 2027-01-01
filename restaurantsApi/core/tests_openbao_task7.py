import base64
import io
import json
from pathlib import Path
from unittest.mock import patch
import urllib.error

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from django.test import TestCase

from core import license_service as ls
from core.models import RevokedLicense
from core.openbao_client import OpenBaoClient, OpenBaoError, canonicalize_payload


class _FakeHTTPResponse:
    def __init__(self, payload: dict):
        self._raw = json.dumps(payload).encode("utf-8")

    def read(self) -> bytes:
        return self._raw

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False


class OpenBaoTask7TestCase(TestCase):
    def setUp(self):
        self.priv = Ed25519PrivateKey.generate()
        self.pub_b64 = base64.b64encode(
            self.priv.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
        ).decode("ascii")

    def test_sign_license_payload_matches_license_service_verify(self):
        mid = "OB11-2233-4455-6677"
        payload = {"machine_id": mid, "tenant_id": "tenant-resto-1", "tier": "LIFETIME"}
        seen_inputs: list[bytes] = []

        def fake_urlopen(req, timeout=8.0):
            url = req.full_url
            if url.endswith("/v1/auth/approle/login"):
                return _FakeHTTPResponse({"auth": {"client_token": "tok-123", "lease_duration": 3600}})
            if url.endswith("/v1/transit/keys/restoerp-license"):
                return _FakeHTTPResponse({"data": {"keys": {"1": {"public_key": self.pub_b64}}}})
            if url.endswith("/v1/transit/sign/restoerp-license"):
                body = json.loads(req.data.decode("utf-8"))
                raw_input = base64.b64decode(body["input"])
                seen_inputs.append(raw_input)
                sig = self.priv.sign(raw_input)
                return _FakeHTTPResponse({"data": {"signature": f"vault:v1:{base64.b64encode(sig).decode()}"}})
            raise AssertionError(f"Unexpected URL: {url}")

        client = OpenBaoClient(addr="http://127.0.0.1:8200", role_id="r-1", secret_id="s-1")
        with patch("urllib.request.urlopen", side_effect=fake_urlopen):
            pub = client.fetch_public_key_b64()
            self.assertEqual(pub, self.pub_b64)
            token = client.sign_license_payload(payload)

        self.assertTrue(token.startswith("RS2."))
        self.assertEqual(seen_inputs[0], canonicalize_payload(payload))

        with patch.object(ls, "LICENSE_ED25519_PUBLIC_KEY_B64", pub):
            self.assertTrue(ls.verify_product_key(mid, token, expected_tenant_id="tenant-resto-1"))
            self.assertFalse(ls.verify_product_key(mid, token, expected_tenant_id="tenant-other"))
            self.assertFalse(ls.verify_product_key("XXXX-YYYY-ZZZZ-0000", token, expected_tenant_id="tenant-resto-1"))

    def test_incomplete_signature_and_expired_token_rejected(self):
        client = OpenBaoClient(addr="http://127.0.0.1:8200", token="expired-tok")

        def bad_sig_urlopen(req, timeout=8.0):
            return _FakeHTTPResponse({"data": {"signature": "malformed"}})

        with patch("urllib.request.urlopen", side_effect=bad_sig_urlopen):
            with self.assertRaises(OpenBaoError):
                client.sign_license_payload({"machine_id": "A", "tenant_id": "B"})

        def unauthorized_urlopen(req, timeout=8.0):
            raise urllib.error.HTTPError(req.full_url, 403, "Forbidden", None, io.BytesIO(b"permission denied"))

        with patch("urllib.request.urlopen", side_effect=unauthorized_urlopen):
            with self.assertRaises(OpenBaoError):
                client.fetch_public_key_b64()

    def test_fetch_db_credentials_reuses_valid_lease(self):
        call_count = {"creds": 0}

        def fake_urlopen(req, timeout=8.0):
            call_count["creds"] += 1
            return _FakeHTTPResponse(
                {
                    "lease_id": "database/creds/resto-runtime/abc",
                    "lease_duration": 3600,
                    "data": {"username": "v-approle-resto-1", "password": "dyn-password-1"},
                }
            )

        client = OpenBaoClient(addr="http://127.0.0.1:8200", token="tok-ok")
        with patch("urllib.request.urlopen", side_effect=fake_urlopen):
            c1 = client.fetch_db_credentials()
            c2 = client.fetch_db_credentials()

        self.assertEqual(c1["username"], "v-approle-resto-1")
        self.assertEqual(c1, c2)
        self.assertEqual(call_count["creds"], 1)

    def test_revoked_legacy_machine_id_blocks_verification(self):
        legacy_mid = "LEGA-CY00-1111-2222"
        new_mid = "GUID-NEW0-3333-4444"
        key = ls.generate_valid_product_key(new_mid)
        rev = RevokedLicense.objects.create(machine_id=legacy_mid, tenant_id="", reason="stolen_legacy_hw")
        try:
            with patch.object(ls, "ALLOW_LEGACY_HMAC_KEYS", True), patch.object(
                ls, "get_legacy_machine_ids", return_value=[legacy_mid]
            ):
                self.assertFalse(ls.verify_product_key(new_mid, key))
        finally:
            rev.delete()

    def test_no_private_keys_committed_in_openbao_infra(self):
        infra_dir = Path(__file__).resolve().parents[2] / "infra" / "openbao"
        for f in infra_dir.rglob("*"):
            if f.is_file():
                text = f.read_text(encoding="utf-8", errors="ignore")
                self.assertNotIn("PRIVATE KEY", text, f"Private key material found in {f}")
                self.assertNotIn("hvs.", text, f"Vault token found in {f}")
