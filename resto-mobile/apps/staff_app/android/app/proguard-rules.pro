# RestoERP Staff App Release R8/ProGuard Rules
-keep class io.flutter.app.** { *; }
-keep class io.flutter.plugin.** { *; }
-keep class io.flutter.util.** { *; }
-keep class io.flutter.view.** { *; }
-keep class io.flutter.** { *; }
-keep class io.flutter.plugins.** { *; }
-dontwarn com.google.android.play.core.**

# flutter_secure_storage
-keep class com.it_nomads.fluttersecurestorage.** { *; }
-keep class androidx.security.crypto.** { *; }

# freeRASP / Talsec (9.2.1 uses app.talsec.rasp.flutter)
-keep class app.talsec.rasp.flutter.** { *; }
-dontwarn app.talsec.rasp.flutter.**
-keep class com.aheaditec.freerasp.** { *; }
-dontwarn com.aheaditec.freerasp.**
-keep class com.aheaditec.talsec_security.** { *; }
-dontwarn com.aheaditec.talsec_security.**
