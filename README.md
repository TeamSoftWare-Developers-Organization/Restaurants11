# 🍽️ RestoERP / RestoSystem — Smart Restaurant Management & POS Platform by TechTwo

[![Next.js](https://img.shields.io/badge/Next.js-16.1.5-black?logo=next.js)](https://nextjs.org/)
[![React](https://img.shields.io/badge/React-19.2.3-61DAFB?logo=react)](https://react.dev/)
[![Tauri](https://img.shields.io/badge/Tauri_v2-Desktop_Suite-24C8DB?logo=tauri)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-Axum_%7C_Tonic_gRPC-000000?logo=rust)](https://www.rust-lang.org/)
[![Scala 3](https://img.shields.io/badge/Scala-3.3.4-DC322F?logo=scala)](https://www.scala-lang.org/)
[![Spring Boot](https://img.shields.io/badge/Spring_Boot-3.4.3-6DB33F?logo=spring)](https://spring.io/projects/spring-boot)
[![Flutter](https://img.shields.io/badge/Flutter-3.50.2_%7C_freerasp_9.2.1-02569B?logo=flutter)](https://flutter.dev/)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-17_RLS-336791?logo=postgresql)](https://www.postgresql.org/)
[![OpenBao](https://img.shields.io/badge/OpenBao-Transit_%7C_AppRole-FFCF25)](https://openbao.org/)
[![ZATCA Compliant](https://img.shields.io/badge/E--Invoicing-ZATCA_Phase_2-008080)](https://zatca.gov.sa/)
[![CI/CD](https://img.shields.io/badge/GitHub_Actions-4%2F4_Passing-2EA44F?logo=github-actions)](#ci-cd--testing-pipeline)
[![Team](https://img.shields.io/badge/Team-TechTwo-blue.svg)](#license)

A modern, cloud-native, multi-tenant, and standalone desktop-capable **Restaurant Enterprise Resource Planning (ERP)** and **Point of Sale (POS)** platform. Built on **Rust (`resto-cloud`)**, **Scala 3 + Spring Boot (`resto-services`)**, **Flutter (`resto-mobile`)**, **Tauri v2** (replacing Electron.js), **Next.js 16**, and **Django Ninja**, hardened with **PostgreSQL 17 RLS**, **OpenBao Transit/AppRole**, **mTLS (`x509-parser 0.16`)**, **OpenTimestamps (`.ots`)**, and **freerasp 9.2.1**.

---

## 🌐 Language Navigation / دليل اللغات
- [English Documentation](#-english-overview)
- [Modern Architecture & Tech Stack](#-modern-tech-stack--architecture)
- [النسخة العربية (Arabic Documentation)](#-نظام-إدارة-المطاعم-المتكامل-الذكي-باللغة-العربية)
- [التقنيات المعتمدة والمحدَّثة حديثاً (Tech Stack)](#-التقنيات-المعتمدة-والمحدثة-حديثا-tech-stack)

---

## 🏗️ Modern Tech Stack & Architecture

> **Baseline:** `main @ 601ee6a` — **Electron.js** has been completely replaced by **Tauri v2** with a pure Rust core (`lib.rs`, free of `JobGuard` and `tauri_plugin_shell`).

| Layer / Component | Technologies & Versions | Primary Role |
| :--- | :--- | :--- |
| **Core Cloud Server (`resto-cloud`)** | `Rust` · `Axum 0.8` · `tokio 1` · `sqlx 0.8` · `Async-GraphQL 7` · `Tonic gRPC 0.12` | Hardened GraphQL gateway (Introspection disabled, `depth(6)`, `complexity(100)`), offline sync & KDS/driver streaming via gRPC, delivery dispatch, loyalty, custody settlement, and manual subscriptions (`CASH` / `BANK_TRANSFER` only). |
| **Security, Isolation & Cryptography** | `PostgreSQL 17` (`RLS`, migrations `0001..0008`, role `resto_app_rw`) · `OpenBao` (`AppRole` + `Transit` / `Ed25519` + dynamic DB creds) · `mTLS` · `x509-parser 0.16` (`cert_identity.rs`) | Strict tenant isolation, immutable `audit_hash_chain` (`tenant_chain_heads` + `Merkle Root`), client certificate identity validation (`SAN URI` `urn:restoerp:tenant:<uuid>`, `SAN DNS` `tenant-<uuid>`, `Subject CN` `tenant:<uuid>` + `GRPC_REQUIRE_CERT_TENANT_CLAIM`), `RS2.*` licenses (`Ed25519`), and `RQR1.*` HMAC pickup QR signing. |
| **Messaging, Cache & Archival** | `Redis` · `RabbitMQ` (`resto.events.topic`) · `Cloudflare R2` | Atomic delivery claim locking (with conditional PostgreSQL fallback on Redis outage), event queues `order.delivered.loyalty` and `q.order.ai.analytics` (`order.ai.analytics`), and `.ots` proof storage. |
| **Auxiliary Services (`resto-services`)** | `Spring Boot 3.4.3` · `Scala 3.3.4` · `Spring Batch` · `OpenTimestamps` (`.ots`) · `Spring AI 1.0.0-M6` | Zakat & BCG matrix calculations, daily Merkle root anchoring (`dailyMerkleAnchorJob`), and PII-free `ExecutiveBriefService` (`Fail-Closed` with `openai`/`gemini`). |
| **Desktop Client (replaces Electron.js)** | `Tauri v2` · `ed25519-dalek 2` · `SQLCipher` (`Outbox`) · `DPAPI` · `ESC/POS 80mm` · `ZKTeco` (port `4370`) | Lightweight native Windows cashier client with pure Rust core (`get_core_status`, `get_hardware_fingerprint`, `verify_license_blob`, `print_receipt_80mm`, `check_zkteco_connection`), local `RS2.*` verification, and encrypted offline outbox. |
| **Mobile Suite (`resto-mobile`)** | `Flutter 3.50.2` · `Dart 3.14.2` · `freerasp 9.2.1` (`certificateHashes`/`appBundleIds`/`appTeamId`) · `AGP 9.3.1` · `R8` + `--obfuscate` · `FLAG_SECURE` · `SSL Pinning` · `flutter_secure_storage 9.2.4` · `mobile_scanner 6.0.11` · `FCM` | `driver_app` and `staff_app` sharing `resto_core_client` (`minSdk = 23`, Fail-Closed release signing via `key.properties`/env vars, `MethodChannel("com.techtwo.resto/screen_security")`, `network_security_config.xml`, and `data_extraction_rules.xml`). |
| **Frontend & Legacy Core Modules** | `restaurant-frontend` (`Next.js 16.1.5` / `React 19.2.3` / `TypeScript`) · `Django` (`Pillow`, `Decimal`, `ZATCA` in `qr_generator.py`) | Web ERP interface (including `/custody` and `/loyalty`), `img.verify()` logo checks, `select_for_update()` locking, and ZATCA TLV QR generation (`_truncate_utf8_bytes` 255-byte UTF-8 cap, `UTC`, `Decimal`, `ROUND_HALF_UP`). |
| **Networking & Infrastructure** | `Headscale` · `step-ca` · `NGinx TLS Passthrough` (port `50051`) | Isolates internal ports (`8200` / `5432` / `8090`), issues tenant `mTLS` client certificates, and forwards raw TLS to `Tonic gRPC`. |
| **CI/CD Pipelines** | `GitHub Actions` (4 pipelines) | `Windows Installer (Tauri)` · `Resto Cloud (Rust + Live PostgreSQL 17 RLS)` · `Resto Services (JVM: Scala 3 + Spring Boot)` · `Resto Mobile (Flutter + Android Release R8/Obfuscate)`. |

### Security Controls & Verification Tooling (Non-Runtime)
- **Automated Verification:** `cargo test` (including `field_integration.rs` 6/6 and unit tests 9/9 on `src-tauri`) · `cargo-fuzz` (`resto-cloud/fuzz/`) · `rcgen` · `JUnit` · `ScalaTest` · `flutter test` · shared crypto test vectors (`docs/test-vectors/ledger_v1.json`).
- **Field Audit Tooling (Maneuver #31):** `Gitleaks` (secret scanning) · `mitmproxy` (`SSL Pinning` MITM rejection verification).
- **Subscription Payments:** Manual `CASH` and `BANK_TRANSFER` workflows only — no external payment gateway dependencies in `resto-cloud`.

---

## 🌟 English Overview

### 💡 Key Modules & Capabilities

#### 1. ⚡ High-Performance Point of Sale (POS) & Checkout Engine
- **Ergonomic, Touch-Optimized Cashier Bar:** Ultra-compact, fast layout for POS cashiers with unified responsive heights and keyboard navigation.
- **Instant Payment Modalities:** One-touch buttons for Cash (`نقدي`), Card/Mada (`بطاقة`), and Credit/Deferred (`آجل`) payments.
- **Hold Orders & Fast Invoice Viewer:** Side-by-side quick buttons for parking pending tickets (`طلب معلق`) and instantly previewing/printing thermal invoices in a streamlined pop-up modal without leaving POS.
- **Expanded Items & Cart Workspace:** Optimized ergonomic layout maximizing item selection and cart area for high-volume checkout.
- **Inline Shift & Expense Quick-Actions:** Direct inline links to register on-the-fly shift expenses (`+ تسجيل مصروف`) or initiate shift handover/closing (`إغلاق الوردية`).
- **Barcode & Fast Scan Engine:** Automatic barcode scanning for retail packs and menu items with instant cart incrementation.
- **Smart Recommendations (Market Basket Analysis):** On-the-fly cross-selling suggestions based on transaction history and item co-occurrence matrices.
- **Multi-Order Workflow:** Comprehensive routing for **Dine-in (صالة)** with table management, **Takeaway (سفري)**, and **Delivery (توصيل)**.
- **Standardized Currency:** Standardized Libyan Dinar (`LYD` / `د.ل`) across all financial calculations.

#### 2. ⚡ SuperDev Suite & Automated PostgreSQL Database Provisioning (Zafer & Ayoub Exclusive)
- **1-Click Automated PostgreSQL Setup (`/core/license/superdev/auto-setup-postgres/`):**
  - When PostgreSQL server is installed on the client machine, a single button click connects to the DBMS, creates the `restaurant_db` UTF8 database, updates `.env`, applies all Django migrations, and verifies admin credentials automatically.
- **Hardware-Locked Machine ID Licensing:**
  - Calculates a cryptographic hardware footprint (`Machine ID`) and supports offline `RS2.*` (`Ed25519` via `ed25519-dalek`) and legacy product key activation.
- **Strict Multi-Layer Device Authorization:**
  - Strictly bound to **Zafer's and Ayoub's authorized personal hardware** (`E165-594A-81A8-FF6F` + paired tokens), invisible and blocked from client terminals and standard admin accounts.
  - Secret developer device pairing via shortcut (`Ctrl + Shift + Alt + D` or 5-click header trigger) with master passcode verification.
- **Central Biometric Terminal & Network Architecture Management:**
  - Network configuration (Device Static IP, port `4370`, daemon bridge `4444`, ADMS push `8888`, emergency backup `5003`, and live socket diagnostics) is exclusively governed under SuperDev access and stored centrally in `RestaurantSettings`.
- **Licensing Test Lab & Wall-Clock 1-Hour Trial Mode:**
  - Absolute wall-clock calculation ($60\text{ minutes} = 3600\text{ seconds}$) from `installed_at` UTC, anti-tampering clock rollback detection ($t < t_{\text{installed}}$), and instant `visibilitychange` / `focus` lock synchronization.

#### 3. 🖥️ Standalone Desktop Suite (Tauri v2 Windows Installer — replaces Electron.js)
- **Native Windows Desktop Installer (`dist/RestoERP Setup 1.0.0.exe`):** Pre-compiled 64-bit NSIS installer built via **Tauri v2** (Electron.js removed).
- **Hardened Pure-Rust Core (`restaurant-frontend/src-tauri/src/lib.rs`):** Exposes `get_core_status`, `get_hardware_fingerprint`, `verify_license_blob`, `print_receipt_80mm`, and `check_zkteco_connection` — without `JobGuard` or `tauri_plugin_shell`.
- **Offline Encrypted Outbox & Windows Security:** `SQLCipher` outbox, `DPAPI` secret protection, `ESC/POS 80mm` thermal printing, and `ZKTeco` TCP/IP connectivity on port `4370`.
- **Intelligent Dual-Mode API Routing (`api.ts`):** Routes locally inside localhost/Tauri v2 while preserving cloud endpoints in production, with CORS custom header support (`X-SuperDev-Device-Token`, `X-Device-Machine-Id`) and 15-second timeouts.
- **Automation Scripts:** `install_system.bat`, `setup_system.bat`, `run_system.bat`, and `launch_hidden.vbs` for streamlined Windows deployment.

#### 4. 🤖 AI & Machine Learning Suite
- **👆 Biometric Attendance & Ethernet Cable Hardware Bridge:**
  - **OpenCV & CLAHE Preprocessing** ($128 \times 128$) + **TensorFlow CNN** 128-dimensional embeddings.
  - **Dedicated Ethernet LAN (`pyzk`):** Multi-port architecture (`4370` default, `4444` bridge, `8888` ADMS push, `5003` backup) with role-based smartphone WebAuthn restricted to Managers.
- **📈 AI Stock Depletion & Demand Forecasting:** Linear regression and rolling averages predicting depletion timelines.
- **🛒 Market Basket Analysis:** Association rule mining for cross-selling suggestions on POS.
- **🛡️ AI Financial Fraud & Cash Anomaly Detector:** Shift variance, discount ratio, and cancellation anomaly scoring.
- **🍳 AI Kitchen Intelligence & Synchronized Dish Firing (`sync_order_firing`).**
- **📅 AI Reservation No-Show Guard:**
  $$P(\text{No-Show}) = \sigma\left(w_1 \cdot \text{LeadTime} + w_2 \cdot \text{PartySize} + w_3 \cdot \text{PeakHour} + w_4 \cdot \text{CustomerHistory}\right)$$
- **📊 AI Menu Engineering Matrix (BCG Matrix)** (also integrated in `resto-services` via Scala 3).
- **👥 AI Predictive Staff Rostering & Labor Cost Optimizer.**
- **📊 AI Executive Operations Digest:** `ExecutiveBriefService` (`Fail-Closed` with `Spring AI`, PII-free prompt) and `GET /api/core/ai/executive-brief/`.

#### 5. ⚡ One-Click Auto Purchase Orders & Weighted Average Costing
- Bridges stock depletion forecasts directly to draft purchase orders (`PO-AUTO-{timestamp}`) and one-click warehouse receipt (`POST /purchases/{id}/receive/`), updating weighted average unit cost atomically:
  $$\text{New Cost} = \frac{(\text{Current Qty} \times \text{Current Cost}) + (\text{New Qty} \times \text{Invoice Price})}{\text{Current Qty} + \text{New Qty}}$$

#### 6. 🕒 Shift Variance, Cash Reconciliation, Custody & Deficit Deduction
- Exact cash reconciliation (`POST /api/payments/shifts/{shift_id}/close/`):
  $$\text{Expected Cash} = \text{Opening Balance} + \text{Cash Sales} + \text{Cash In} - \text{Cash Out}$$
  $$\text{Variance} = \text{Actual Counted Cash} - \text{Expected Cash}$$
- Status classification (`BALANCED`, `SURPLUS`, `DEFICIT`), salary shortage deductions with mandatory Admin approval, and driver custody settlement via `resto-cloud` (`GROSS_COD`, `NET_AFTER_COMMISSION`, `variance_minor`).

#### 7. 💰 Dashboard Profit Margin, Treasury Settlement & ZATCA Phase 2
- Real-time profit margin & COGS (`GET /api/payments/dashboard/profit-margin-and-deficits`), one-click/batch deficit settlement, and profit transfer to main treasury.
- **ZATCA TLV Base64 QR Codes (`qr_generator.py`):** Strict `Decimal` (`MONEY_PREC`, `ROUND_HALF_UP`), `UTC` timestamps (`_format_zatca_timestamp`), and safe **255-byte UTF-8 truncation** (`_truncate_utf8_bytes`) for A4 and pure B&W 80mm thermal receipts.

#### 8. 📱 Mobile Delivery & Staff Apps (`resto-mobile`)
- **`driver_app`:** Arabic RTL, `DRIVER`-only role gate, atomic `claimDeliveryOrder` (`409 Conflict` handling), progressive PII disclosure, `RQR1.*` HMAC QR pickup scanner (`mobile_scanner`), automatic in-memory PII wipe on delivery completion, and read-only custody/settlements.
- **`staff_app`:** `MANAGER` bound to live GraphQL contract + `WAITER` floor abstraction (`DiningFloorRepository`).
- **Hardening (`resto_core_client`):** `freerasp 9.2.1`, `SSL Pinning` (`trustedCaPemBytes`), native `FLAG_SECURE` (`MethodChannel`), `flutter_secure_storage`, `R8` + `--obfuscate`, and `minSdk = 23`.

---

## 🚀 Installation & Quick Start

### 1. Automated Installation (Windows)
```bash
install_system.bat
```

### 2. Manual Django Backend Setup
```bash
cd restaurantsApi
python -m venv .venv
# Windows: .venv\Scripts\activate  |  macOS/Linux: source .venv/bin/activate
pip install -r requirements.txt
python manage.py migrate
python manage.py runserver 127.0.0.1:8000
```
- **API:** `http://127.0.0.1:8000/` · **Swagger:** `http://127.0.0.1:8000/api/docs`

### 3. Next.js Frontend Setup (with Bun)
```bash
cd restaurant-frontend
bun install
bun run dev     # http://localhost:3005/
bun run build
```

### 4. Desktop Application (Tauri v2)
```bash
# Development
bun run desktop:dev

# Release Windows Installer (.exe)
bun run desktop:dist

# Rust Core & Field Integration Tests (15 tests: 9 lib + 6 field_integration)
cargo test --manifest-path restaurant-frontend/src-tauri/Cargo.toml
```

### 5. Cloud & Mobile Services
- **`resto-cloud` (Rust):** `cargo check --workspace` / `cargo test --workspace` (see `resto-cloud/README.md` for `step-ca` `SAN`/`CN` formats and `GRPC_REQUIRE_CERT_TENANT_CLAIM`).
- **`resto-services` (JVM):** Spring Boot `3.4.3` + Scala `3.3.4` (`mvn test`).
- **`resto-mobile` (Flutter):** `flutter analyze` / `flutter test` across `resto_core_client`, `driver_app`, and `staff_app`.

---

## 🔑 Demo & Operational Accounts (الحسابات التجريبية)

```bash
cd restaurantsApi
python manage.py seed_demo_users
```

| Role / الدور | Username | Password | Permissions & Coverage |
|---|---|---|---|
| **SuperDev Master (ظافر)** | `zafer` | `Password@123` | Exclusive SuperDev Portal, PostgreSQL Setup & License Generator |
| **SuperDev Master (أيوب)** | `ayoub` | `Password@123` | Exclusive SuperDev Portal, PostgreSQL Setup & License Generator |
| **System Administrator (مدير النظام)** | `admin` | `Password@123` | Full superuser access across all restaurant operations |
| **POS Cashier (كاشير نقطة البيع)** | `cashier1` | `Password@123` | POS, Orders, Tables, Reservations, Drawer |
| **Kitchen Chef & KDS (شيف المطبخ)** | `chef_kds` | `Password@123` | Kitchen Display System (KDS), Order status |
| **Dining Waiter (نادل الصالة)** | `waiter1` | `Password@123` | Table management, Dine-in ordering |
| **Inventory Manager (مسؤول المخزن والمشتريات)** | `inventory_mgr` | `Password@123` | Inventory, Stocktaking, Recipes, POs |

---
---

## 🇸🇦 نظام إدارة المطاعم المتكامل الذكي (باللغة العربية)

نظام سحابي ومكتبي متكامل ومتقدم لإدارة المنشآت والمطاعم ونقاط البيع السريعة، مبني على منظومة حديثة تجمع بين **Rust (`resto-cloud`)** و**Scala 3 + Spring Boot (`resto-services`)** و**Flutter (`resto-mobile`)** وتطبيق سطح المكتب الأصلي **Tauri v2** (بديل Electron.js) و**Next.js 16** و**Django Ninja**، مع حماية متقدمة عبر **PostgreSQL 17 RLS** و**OpenBao Transit/AppRole** و**mTLS (`cert_identity.rs`)** و**freerasp 9.2.1**، ومدعوم بخوارزميات **الذكاء الاصطناعي (AI)** لتحليل البيانات، كشف الاحتيال، التنبؤ بالمخزون، جدولة المطبخ، هندسة المنيو، وبوابة **SuperDev** الحصرية لظافر وأيوب.

---

## 🛠️ التقنيات المعتمدة والمحدَّثة حديثاً (Tech Stack)

> **خط الأساس:** `main @ 601ee6a` — تمت إزالة **Electron.js** واستبداله بالكامل بـ **Tauri v2** (بنواة Rust خالصة في `lib.rs` بدون `JobGuard` أو `tauri_plugin_shell`).

| الطبقة / المكون | التقنيات والأدوات المعتمدة | الدور الأساسي |
| :--- | :--- | :--- |
| **الخادم الأساسي (`resto-cloud`)** | `Rust` · `Axum 0.8` · `tokio 1` · `sqlx 0.8` · `Async-GraphQL 7` · `Tonic gRPC 0.12` | بوابة GraphQL محصّنة (تعطيل Introspection، `depth(6)`، `complexity(100)`)، مزامنة أوفلاين وبث KDS/السائقين عبر gRPC، التوصيل، الولاء، العهدة، والاشتراكات (`CASH` و`BANK_TRANSFER` فقط). |
| **الأمان وعزل البيانات والتشفير** | `PostgreSQL 17` (`RLS`، هجرات `0001..0008`، دور `resto_app_rw`) · `OpenBao` (`AppRole` + `Transit` / `Ed25519` + أسرار DB الديناميكية) · `mTLS` · `x509-parser 0.16` (`cert_identity.rs`) | عزل كامل للمستأجرين، سلسلة تدقيق مشفّرة (`audit_hash_chain` + `tenant_chain_heads` + `Merkle Root`)، التحقق من هوية المستأجر في الشهادات (`SAN URI` / `SAN DNS` / `Subject CN` + `GRPC_REQUIRE_CERT_TENANT_CLAIM`)، تراخيص `RS2.*` (`Ed25519`)، وتوقيع QR الاستلام `RQR1.*` بـ `HMAC`. |
| **المراسلة والتخزين المؤقت والأرشفة** | `Redis` · `RabbitMQ` (`resto.events.topic`) · `Cloudflare R2` | القفل الذري لطلبات التوصيل (مع تحديث شرطي احتياطي في PostgreSQL عند تعطل Redis)، أحداث `order.delivered.loyalty` و`q.order.ai.analytics` (`order.ai.analytics`)، وحفظ إثباتات الطابع الزمني `.ots`. |
| **الخدمات المساندة (`resto-services`)** | `Spring Boot 3.4.3` · `Scala 3.3.4` · `Spring Batch` · `OpenTimestamps` (`.ots`) · `Spring AI 1.0.0-M6` | حسابات الزكاة ومصفوفة BCG، التثبيت اليومي لجذور Merkle (`dailyMerkleAnchorJob`)، وموجز `ExecutiveBriefService` (`Fail-Closed` مع `openai`/`gemini` وخلوّ الطلب من PII). |
| **عميل سطح المكتب (بديل Electron.js)** | `Tauri v2` · `ed25519-dalek 2` · `SQLCipher` (`Outbox`) · `DPAPI` · `ESC/POS 80mm` · `ZKTeco` (منفذ `4370`) | تطبيق كاشير Windows أصلي بنواة Rust خالصة (`get_core_status`، `get_hardware_fingerprint`، `verify_license_blob`، `print_receipt_80mm`، `check_zkteco_connection`)، تحقق محلي من تراخيص `RS2.*`، ومخزن أوفلاين مشفّر. |
| **تطبيقات الجوال (`resto-mobile`)** | `Flutter 3.50.2` · `Dart 3.14.2` · `freerasp 9.2.1` (`certificateHashes`/`appBundleIds`/`appTeamId`) · `AGP 9.3.1` · `R8` + `--obfuscate` · `FLAG_SECURE` · `SSL Pinning` · `flutter_secure_storage 9.2.4` · `mobile_scanner 6.0.11` · `FCM` | تطبيقَي `driver_app` و`staff_app` والحزمة المشتركة `resto_core_client` (`minSdk = 23`، توقيع `release` Fail-Closed، حجب لقطات الشاشة عبر `MethodChannel("com.techtwo.resto/screen_security")`، وقواعد `network_security_config.xml` و`data_extraction_rules.xml`). |
| **الواجهة الأمامية والوحدات القائمة** | `restaurant-frontend` (`Next.js 16.1.5` / `React 19.2.3` / `TypeScript`) · وحدات `Django` (`Pillow`، `Decimal`، `ZATCA` في `qr_generator.py`) | واجهة الويب (31/31 صفحة متضمنة `/custody` و`/loyalty`)، فحص الصور عبر `img.verify()`، أقفال `select_for_update()`، وتوليد رموز ZATCA بحد 255 بايت UTF-8 (`_truncate_utf8_bytes`) و`UTC` و`Decimal` (`ROUND_HALF_UP`). |
| **الشبكة والبنية التحتية** | `Headscale` · `step-ca` · `NGinx TLS Passthrough` (منفذ `50051`) | عزل المنافذ الداخلية (`8200` / `5432` / `8090`) داخل شبكة خاصة، إصدار شهادات `mTLS` للمستأجرين، وتمرير TLS المباشر إلى `Tonic gRPC`. |
| **التكامل المستمر (CI/CD)** | `GitHub Actions` (4 مسارات خضراء) | `Windows Installer (Tauri)` · `Resto Cloud (Rust + Live PostgreSQL 17 RLS)` · `Resto Services (JVM)` · `Resto Mobile (Flutter + Android Release R8/Obfuscate)`. |

### ضوابط الأمان وأدوات الفحص ومناورة `#31` (خارج تبعيات التشغيل الإنتاجي)
- **التحقق والاختبارات:** `cargo test` (بما فيها `9` اختبارات وحدة + `6` في `field_integration.rs` لـ `src-tauri`) · `cargo-fuzz` (`resto-cloud/fuzz/`) · `rcgen` · `JUnit` · `ScalaTest` · `flutter test` · متجهات `docs/test-vectors/ledger_v1.json`.
- **أدوات التدقيق الميداني (`#31`):** `Gitleaks` (فحص الأسرار) · `mitmproxy` (اختبار رفض MITM عبر `SSL Pinning`).

---

### 🌟 المميزات والوحدات الرئيسية (النسخة العربية)

#### 1. 🛒 نقطة البيع السريعة (POS) وشريط الكاشير الذكي
- شريط دفع متناسق لشاشات اللمس مع أزرار فورية (**نقدي**، **بطاقة**، **آجل**)، إدارة **الطلبات المعلقة** ومعاينة الفاتورة الحرارية **80mm** عبر نافذة منبثقة دون مغادرة البيع، إجراءات وردية ومصروفات مباشرة، دعم الباركود، اقتراحات سلة المشتريات (Cross-Selling)، مسارات **الصالة** و**السفري** و**التوصيل**، واعتماد الدينار الليبي (`د.ل` / `LYD`).

#### 2. ⚡ بوابة المطورين الفائقين والتهيئة التلقائية لـ PostgreSQL (`SuperDev`)
- إنشاء وتهيئة `restaurant_db` وتحديث `.env` وتطبيق الهجرات بنقرة واحدة (`/core/license/superdev/auto-setup-postgres/`)، حماية عتادية صارمة حصرية لظافر (`E165-594A-81A8-FF6F`) وأيوب، إدارة مركزية لأجهزة البصمة الشبكية في `RestaurantSettings`، وفترة تجريبية لمدة ساعة كاملة بالوقت الفعلي المطلق مع حماية ضد إرجاع ساعة النظام ومزامنة لحظية عند استيقاظ الجهاز.

#### 3. 🖥️ تطبيق سطح المكتب المستقل (`Tauri v2` — بديل `Electron.js`)
- حزمة تثبيت ويندوز (`dist/RestoERP Setup 1.0.0.exe`) بنواة Rust خالصة في `lib.rs` بدون `JobGuard` أو `tauri_plugin_shell`، وتغطية `DPAPI` و`SQLCipher Outbox` وطباعة `ESC/POS 80mm` واتصال `ZKTeco` (`4370`)، وتوجيه API ذكي مزدوج (`api.ts`) مع ترويسات CORS مخصصة ومهلة 15 ثانية وسكربتات `install_system.bat` و`setup_system.bat` و`run_system.bat`.

#### 4. 🤖 حزمة الذكاء الاصطناعي وتعلم الآلة (`AI & ML`)
- الحضور والانصراف بالبصمة الشبكية عبر كابل الإيثرنت (`pyzk` على المنافذ `4370` / `4444` / `8888` / `5003`) ومعالجة `OpenCV CLAHE` + `TensorFlow CNN`، حصر بصمة الهاتف (`WebAuthn`) بالمدير، التنبؤ بنفاد المخزون، تحليل سلة المشتريات، كشف التلاعب المالي وعجز الخزينة، الجدولة المتزامنة للمطبخ (`sync_order_firing`)، حارس الحجوزات (`No-Show Guard`)، مصفوفة هندسة المنيو (`BCG`)، الجدولة الذكية للورديات، والموجز التنفيذي للإدارة (`ExecutiveBriefService` بوضع `Fail-Closed` وبلا PII).

#### 5. ⚡ أوامر الشراء المؤتمتة، العهدة، الجرد، الرواتب، و`ZATCA` المرحلة الثانية
- توليد مسودة أمر شراء (`PO-AUTO-{timestamp}`) وترحيله للمخزن مع متوسط التكلفة المرجح، محرك تسوية الورديات (`BALANCED` / `SURPLUS` / `DEFICIT`) وكشف هامش الربح وخصم العجز والتأخير والغياب من الرواتب باعتماد المدير، حماية إضافة الأصناف (`Ingredient Guard`) والباركود للمواد الخام، تصميم متجاوب `RTL` مع درج جانبي للهواتف وفاتورة حرارية أبيض وأسود نقية (`Pure B&W`)، وتوليد رمز **ZATCA TLV Base64 QR** بترميز `UTF-8` (حد 255 بايت عبر `_truncate_utf8_bytes`) و`UTC` و`Decimal`.

---

## 📄 الترخيص (License)
هذا المشروع مطوّر ومملوك بواسطة **TeamSoftWare Developers Organization** لخدمة حلول إدارة المطاعم والضيافة.  
All rights reserved © 2026–2027.
