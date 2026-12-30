# Selects the Kotlin compiler and its standard library, and checks the tools of the Android SDK.
# build.sh sources this file, and `exact setup` runs it, so both accept the same installations.
given_kotlinc="${KOTLINC:-/Applications/Android Studio.app/Contents/plugins/Kotlin/kotlinc/bin/kotlinc}"
kotlinc=$given_kotlinc
if [ ! -x "$kotlinc" ]; then
    kotlinc="$HOME/.local/kotlinc/bin/kotlinc"
    [ -x "$kotlinc" ] || kotlinc=$(command -v kotlinc || true)
    # Android Studio can install its launcher without the executable bit. Bash runs it.
    [ -n "$kotlinc" ] || [ ! -f "$given_kotlinc" ] || kotlinc=$given_kotlinc
fi
kotlin_compiler_jar=""
kotlin_stdlib="${KOTLIN_STDLIB:-}"
if [ -n "$kotlin_stdlib" ] && [ ! -f "$kotlin_stdlib" ]; then
    echo "KOTLIN_STDLIB names no file: $kotlin_stdlib. Correct the path or unset the variable." >&2
    exit 2
fi
if [ ! -f "$kotlin_stdlib" ] && [ -f "$kotlinc" ]; then
    real_kotlinc=$kotlinc
    if [ -L "$kotlinc" ]; then
        real_kotlinc=$(python3 -I -c 'import os, sys; print(os.path.realpath(sys.argv[1]))' "$kotlinc")
    fi
    kdir=$(CDPATH= cd -P -- "${real_kotlinc%/*}/.." && pwd)
    kotlin_stdlib="$kdir/lib/kotlin-stdlib.jar"
    [ -f "$kotlin_stdlib" ] || kotlin_stdlib="$kdir/libexec/lib/kotlin-stdlib.jar"
fi
gradle_cache="$HOME/.gradle/caches/modules-2/files-2.1"
if [ ! -f "$kotlinc" ] || [ ! -f "$kotlin_stdlib" ]; then
    kotlin_cache="$gradle_cache/org.jetbrains.kotlin"
    kotlin_jars() {
        for file in "$kotlin_cache/$1"/*/*/"$1"-*.jar; do
            dir=${file%/*/*}
            [ -f "$file" ] && [ "${file##*/}" = "$1-${dir##*/}.jar" ] && printf '%s\n' "$file"
        done | sort -Vr
    }
    # Another project may have cached a library too new for this compiler to read.
    while IFS= read -r jar && [ -n "$jar" ]; do
        release_dir=${jar%/*/*}
        version=${release_dir##*/}
        for lib in "$kotlin_stdlib" "$kotlin_cache/kotlin-stdlib/$version"/*/"kotlin-stdlib-$version.jar"; do
            [ -f "$lib" ] || continue
            kotlin_compiler_jar="$jar"
            kotlin_stdlib="$lib"
            break 2
        done
    done <<EOF
$(kotlin_jars kotlin-compiler-embeddable)
EOF
fi
kotlin_compiler_cp=""
if [ -n "$kotlin_compiler_jar" ]; then
    kotlin_compiler_cp="$kotlin_compiler_jar:$kotlin_stdlib"
    # Some compilers depend on an older release of kotlin-reflect.
    for reflect in "$kotlin_cache/kotlin-reflect/$version"/*/"kotlin-reflect-$version.jar"; do
        [ -f "$reflect" ] && break
    done
    [ -f "$reflect" ] || reflect=$(kotlin_jars kotlin-reflect | head -1)
    for extra in \
        "$gradle_cache"/org.jetbrains.kotlinx/kotlinx-coroutines-core-jvm/*/*/kotlinx-coroutines-core-jvm-*.jar \
        "$kotlin_cache/kotlin-script-runtime/$version"/*/"kotlin-script-runtime-$version.jar" \
        "$reflect" \
        "$gradle_cache"/org.jetbrains/annotations/*/*/annotations-*.jar; do
        [ -f "$extra" ] || continue
        case "$extra" in *-sources.jar|*-javadoc.jar) continue ;; esac
        kotlin_compiler_cp="$kotlin_compiler_cp:$extra"
    done
fi
require_kotlin() {
    { [ -n "$kotlin_compiler_jar" ] || [ -f "$kotlinc" ]; } && [ -f "$kotlin_stdlib" ] && return
    echo "The Kotlin compiler or kotlin-stdlib.jar is missing; put kotlinc on PATH, or set KOTLINC and KOTLIN_STDLIB" >&2
    exit 2
}
# Packaging always needs these three tools. A host DEX built without R8 also needs d8.
require_build_tools() {
    for sdk_tool in aapt2 zipalign apksigner "$@"; do
        [ -x "$build_tools/$sdk_tool" ] && continue
        echo "Missing $sdk_tool in $sdk/build-tools. Run sdkmanager 'build-tools;37.0.0'" >&2
        exit 2
    done
}
# The app's own key has the settings of the Play upload key (`toolchain/mobile_release.py`). A
# development build and an app without a keystore use a test key.
require_signing_key() {
    own_key=0
    if [ "$development" = 1 ] || [ -n "$play_input" ]; then return; fi
    case "${EXACT_STORE_KEYSTORE:+k}${EXACT_STORE_ALIAS:+a}${EXACT_STORE_PASSWORD:+p}${EXACT_KEY_PASSWORD:+s}" in
        "") return ;;
        kap|kaps) ;;
        *)
            echo "Set EXACT_STORE_KEYSTORE, EXACT_STORE_ALIAS and EXACT_STORE_PASSWORD, optionally EXACT_KEY_PASSWORD, or none of them for a test key" >&2
            exit 2
            ;;
    esac
    own_key=1
    export EXACT_KEY_PASSWORD="${EXACT_KEY_PASSWORD:-$EXACT_STORE_PASSWORD}"
    # keytool ignores a separate key password for PKCS12. Recover the entry as the Play worker does.
    cat > "$stage/CheckKey.java" <<'JAVA'
import java.io.File;
import java.security.KeyStore;
import java.security.PrivateKey;

class CheckKey {
    public static void main(String[] args) throws Exception {
        var env = System.getenv();
        var store = KeyStore.getInstance(new File(env.get("EXACT_STORE_KEYSTORE")),
            env.get("EXACT_STORE_PASSWORD").toCharArray());
        var key = store.getKey(env.get("EXACT_STORE_ALIAS"), env.get("EXACT_KEY_PASSWORD").toCharArray());
        if (!(key instanceof PrivateKey)) System.exit(1);
    }
}
JAVA
    java --class-path "$stage" "$stage/CheckKey.java" >/dev/null 2>&1 && return
    echo "Cannot use the key $EXACT_STORE_ALIAS in $EXACT_STORE_KEYSTORE. Check EXACT_STORE_ALIAS, EXACT_STORE_PASSWORD and, for a separate key password, EXACT_KEY_PASSWORD" >&2
    exit 2
}
require_ndk() {
    [ -x "$clang" ] && return
    echo "The Android NDK lacks ${clang##*/}. Set host.android.minSdkVersion to a supported API or install an NDK for API $api_level." >&2
    if [ "$api_level" -le 35 ]; then
        echo "Run sdkmanager 'ndk;27.1.12297006'" >&2
    fi
    exit 2
}
