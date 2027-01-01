import base64
import hashlib
import json
import os
from unittest.mock import patch

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from django.contrib.auth import get_user_model
from django.test import Client, TestCase
from ninja_jwt.tokens import RefreshToken

from core import license_service as ls
from core.api import is_superdev_user
from core.models import RevokedLicense, SystemLicense
from employees.models import Employee

User = get_user_model()


class Task2SecurityTestCase(TestCase):
    def setUp(self):
        self.client = Client()
        self.superuser = User.objects.create_superuser(
            username="admin_sec",
            email="admin_sec@test.local",
            password="StrongAdminPassword!9",
            first_name="Admin",
        )
        Employee.objects.create(
            user=self.superuser,
            role="manager",
            permissions=Employee.get_default_permissions_for_role("manager"),
        )

        self.cashier_user = User.objects.create_user(
            username="cashier_sec",
            email="cashier_sec@test.local",
            password="StrongCashierPassword!9",
            first_name="zafer",  # must NOT grant SuperDev!
        )
        Employee.objects.create(
            user=self.cashier_user,
            role="cashier",
            permissions=Employee.get_default_permissions_for_role("cashier"),
        )

        self.inactive_user = User.objects.create_user(
            username="inactive_sec",
            email="inactive_sec@test.local",
            password="ValidPassword!9",
            is_active=False,
        )
        Employee.objects.create(user=self.inactive_user, role="manager")

        self.superdev_user = User.objects.create_user(
            username="zafer",
            email="zafer@restoerp.dev",
            password="StrongDevPassword!9",
            first_name="Zafer",
        )
        Employee.objects.create(
            user=self.superdev_user,
            role="manager",
            permissions={**Employee.get_default_permissions_for_role("manager"), "is_superdev": True},
        )

        self.manager_token = str(RefreshToken.for_user(self.superuser).access_token)
        self.cashier_token = str(RefreshToken.for_user(self.cashier_user).access_token)
        self.superdev_token = str(RefreshToken.for_user(self.superdev_user).access_token)

    def test_login_rejects_default_password_even_in_debug(self):
        with self.settings(DEBUG=True):
            res = self.client.post(
                "/api/auth/login/",
                data=json.dumps({"username": "admin_sec", "password": "Password@123"}),
                content_type="application/json",
            )
        self.assertEqual(res.status_code, 401)
        # Ensure password was NOT silently reset to Password@123
        self.superuser.refresh_from_db()
        self.assertTrue(self.superuser.check_password("StrongAdminPassword!9"))

    def test_login_rejects_inactive_user(self):
        res = self.client.post(
            "/api/auth/login/",
            data=json.dumps({"username": "inactive_sec", "password": "ValidPassword!9"}),
            content_type="application/json",
        )
        self.assertEqual(res.status_code, 401)

    def test_login_success_includes_tenant_id_claim(self):
        res = self.client.post(
            "/api/auth/login/",
            data=json.dumps({"username": "admin_sec", "password": "StrongAdminPassword!9"}),
            content_type="application/json",
        )
        self.assertEqual(res.status_code, 200)
        body = res.json()
        self.assertIn("access", body)
        self.assertIn("refresh", body)
        token = RefreshToken(body["refresh"])
        self.assertIn("tenant_id", token.payload)

    def test_register_employees_and_zakat_enforce_401_and_403(self):
        # 401 without token
        self.assertEqual(
            self.client.post(
                "/api/auth/register/",
                data=json.dumps(
                    {
                        "email": "new@test.local",
                        "password": "Password123!",
                        "first_name": "A",
                        "last_name": "B",
                        "role": "waiter",
                    }
                ),
                content_type="application/json",
            ).status_code,
            401,
        )
        self.assertEqual(self.client.get("/api/employees/").status_code, 401)
        self.assertEqual(self.client.get("/api/zakat/live-summary/").status_code, 401)

        # 403 for cashier (non-manager)
        headers = {"HTTP_AUTHORIZATION": f"Bearer {self.cashier_token}"}
        self.assertEqual(
            self.client.post(
                "/api/auth/register/",
                data=json.dumps(
                    {
                        "email": "new2@test.local",
                        "password": "Password123!",
                        "first_name": "A",
                        "last_name": "B",
                        "role": "waiter",
                    }
                ),
                content_type="application/json",
                **headers,
            ).status_code,
            403,
        )
        self.assertEqual(self.client.get("/api/employees/", **headers).status_code, 403)
        self.assertEqual(self.client.get("/api/zakat/live-summary/", **headers).status_code, 403)

        # 200 for manager
        mgr_headers = {"HTTP_AUTHORIZATION": f"Bearer {self.manager_token}"}
        self.assertEqual(self.client.get("/api/employees/", **mgr_headers).status_code, 200)
        self.assertEqual(self.client.get("/api/zakat/live-summary/", **mgr_headers).status_code, 200)

    def test_first_name_does_not_grant_superdev(self):
        self.assertFalse(is_superdev_user(self.cashier_user))
        self.assertFalse(ls._has_superdev_user_identity(self.cashier_user))

    def test_trial_and_auto_setup_postgres_blocked_outside_local_dev(self):
        dev_headers = {
            "HTTP_AUTHORIZATION": f"Bearer {self.superdev_token}",
            "HTTP_X_SUPERDEV_DEVICE_TOKEN": ls.generate_superdev_device_token("zafer"),
        }
        with patch.dict(os.environ, {"RESTO_MODE": "production"}, clear=False):
            for path in [
                "/api/core/license/trial/start-15days/",
                "/api/core/license/trial/start-1hour/",
                "/api/core/license/trial/expire-now/",
                "/api/core/license/trial/reactivate-lifetime/",
            ]:
                res = self.client.post(path, **dev_headers)
                self.assertEqual(res.status_code, 403, f"Expected 403 for {path}")

            res_pg = self.client.post(
                "/api/core/license/superdev/auto-setup-postgres/",
                data=json.dumps({"db_password": "secret"}),
                content_type="application/json",
                **dev_headers,
            )
            self.assertEqual(res_pg.status_code, 403)

    def test_revoked_license_blocks_both_ed25519_and_hmac_even_with_empty_tenant(self):
        mid = "REV1-2222-3333-4444"
        hmac_key = ls.generate_valid_product_key(mid)
        self.assertTrue(ls.verify_product_key(mid, hmac_key))

        # Build Ed25519 token
        priv = Ed25519PrivateKey.generate()
        pub_b64 = base64.b64encode(
            priv.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
        ).decode()
        payload = base64.urlsafe_b64encode(
            json.dumps({"machine_id": mid, "tenant_id": "tenant-X"}).encode()
        ).rstrip(b"=").decode()
        sig = base64.urlsafe_b64encode(
            priv.sign(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))
        ).rstrip(b"=").decode()
        ed_token = f"RS2.{payload}.{sig}"

        with patch.object(ls, "LICENSE_ED25519_PUBLIC_KEY_B64", pub_b64):
            self.assertTrue(ls.verify_product_key(mid, ed_token, expected_tenant_id="tenant-X"))

            # Revoke by machine_id only with empty tenant_id (simulating legacy pre-0014 record)
            rev = RevokedLicense.objects.create(machine_id=mid, tenant_id="", reason="stolen")
            self.assertFalse(ls.verify_product_key(mid, hmac_key))
            self.assertFalse(ls.verify_product_key(mid, ed_token, expected_tenant_id="tenant-X"))
            rev.delete()

            # Revoke by token_hash only
            rev_hash = RevokedLicense.objects.create(
                token_hash=hashlib.sha256(ed_token.encode()).hexdigest(),
                tenant_id="",
                reason="leaked_ed25519",
            )
            self.assertFalse(ls.verify_product_key(mid, ed_token, expected_tenant_id="tenant-X"))
            self.assertTrue(ls.verify_product_key(mid, hmac_key))
            rev_hash.delete()

    def test_machine_guid_takes_precedence_and_legacy_hmac_fallback(self):
        fake_guid = "11112222-3333-4444-5555-666677778888"
        fake_node = 0x001122334455  # non-multicast MAC
        with patch.object(ls, "_get_windows_machine_guid", return_value=fake_guid), patch(
            "uuid.getnode", return_value=fake_node
        ), patch("platform.node", return_value="POS-TERM-1"), patch.object(
            ls, "is_cloud_environment", return_value=False
        ):
            primary_id = ls.get_or_create_machine_id()
            expected_guid_id = ls._hash_machine_info(f"{fake_guid}-POS-TERM-1")
            legacy_mac_id = ls._hash_machine_info(f"POS-TERM-1-{fake_node}")
            self.assertEqual(primary_id, expected_guid_id)
            self.assertNotEqual(primary_id, legacy_mac_id)
            with patch.object(ls, "ALLOW_LEGACY_HMAC_KEYS", True):
                self.assertIn(legacy_mac_id, ls.get_legacy_machine_ids())
            with patch.object(ls, "ALLOW_LEGACY_HMAC_KEYS", False):
                self.assertEqual(ls.get_legacy_machine_ids(), [])
