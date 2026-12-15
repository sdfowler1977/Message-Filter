set -eu
mkdir -p out/resources/{META-INF/services,assets/notices}
for file in "$sdk"/libs/*.jar;do
 while read -r name;do
 case "$name" in
 META-INF/services/?*) unzip -p "$file" "$name" >>"out/resources/$name";echo >>"out/resources/$name";;
 */*) ;;
 *.properties) unzip -p "$file" "$name" >"out/resources/$name";;
 esac
 done < <(unzip -Z1 "$file")
done
for service in out/resources/META-INF/services/*;do sort -u "$service" -o "$service";done
for file in "$sdk"/libs/*.aar;do
 if unzip -Z1 "$file"|grep -q '^third_party_licenses.txt$'; then unzip -p "$file" third_party_licenses.txt >"out/resources/assets/notices/$(basename "$file" .aar).txt";fi
done
