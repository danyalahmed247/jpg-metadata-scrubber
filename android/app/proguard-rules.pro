# Keep JNA classes and native bindings used by UniFFI
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep interface com.sun.jna.** { *; }
-dontwarn java.awt.**

# Keep UniFFI generated bridge classes and structs
-keep class uniffi.** { *; }
-keepclassmembers class uniffi.** { *; }
-keep class uniffi.scrubber_ffi.** { *; }
-keepclassmembers class uniffi.scrubber_ffi.** { *; }

# Keep Kotlin wrapper API
-keep class app.jpgscrubber.bridge.** { *; }

