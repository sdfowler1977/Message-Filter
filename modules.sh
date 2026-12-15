set -eu
mkdir -p "$1"
fetch_module(){
 IFS=: read -r g a v <<< "$1"
 base=https://repo.maven.apache.org/maven2
 format=jar
 case "$g" in com.google.android.*|com.google.firebase|com.google.mlkit|androidx.*) base=https://dl.google.com/dl/android/maven2; format=aar;; esac
 case "$a" in firebase-annotations|firebase-encoders|annotation|collection|concurrent-futures|genai-schema) format=jar;; esac
 url="$base/${g//.//}/$a/$v/$a-$v"
 for ext in "$format" jar aar; do
 if curl --retry 1 -fsSL "$url.$ext" -o "$2/$a.$ext"; then
 if [[ $ext == aar ]];then unzip -p "$2/$a.aar" classes.jar > "$2/$a.jar";fi
 return 0
 fi
 done
 echo "Missing $1";return 1
}
export -f fetch_module
xargs -P 8 -I % bash -ec 'fetch_module "$1" "$2"' _ % "$1" < modules
