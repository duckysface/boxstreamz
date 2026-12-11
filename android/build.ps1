# Construit l'APK Android de BoxStreamz sans Gradle : aapt2 (ressources), javac, d8 (dex), zipalign, apksigner.
# Prérequis : SDK Android (platforms;android-36, build-tools;36.1.0) dans $env:ANDROID_HOME ou ~\Android\Sdk, JDK 17+.
# Clé de signature : ~\.boxstreamz\android-release.jks (créée au premier passage, à garder : elle sert aux mises à jour).
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$repo = Split-Path $here
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:USERPROFILE 'Android\Sdk' }
$bt = Join-Path $sdk 'build-tools\36.1.0'
$jar = Join-Path $sdk 'platforms\android-36\android.jar'
foreach ($p in $bt, $jar) { if (-not (Test-Path $p)) { throw "Introuvable : $p" } }
$version = ([xml](Get-Content (Join-Path $here 'AndroidManifest.xml'))).manifest.versionName

$out = Join-Path $here 'build'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
$null = New-Item -ItemType Directory -Force "$out\gen", "$out\classes", "$out\dex", "$out\assets\fonts"

# Fichiers servis par le store : les mêmes que sur Windows
Copy-Item "$repo\assets\store.html", "$repo\assets\logo.svg", "$repo\assets\builtin-filters.txt" "$out\assets"
Copy-Item "$repo\assets\fonts\*.woff2" "$out\assets\fonts"

& "$bt\aapt2.exe" compile --dir "$here\res" -o "$out\res.zip"
if ($LASTEXITCODE) { throw 'aapt2 compile' }
& "$bt\aapt2.exe" link -o "$out\base.apk" -I $jar --manifest "$here\AndroidManifest.xml" -A "$out\assets" `
    --java "$out\gen" --min-sdk-version 28 --target-sdk-version 36 --version-name $version "$out\res.zip"
if ($LASTEXITCODE) { throw 'aapt2 link' }

$src = @(Get-ChildItem -Recurse "$here\src", "$out\gen" -Filter *.java | ForEach-Object FullName)
& javac -nowarn -encoding UTF-8 -source 17 -target 17 -Xlint:-options -classpath $jar -d "$out\classes" @src
if ($LASTEXITCODE) { throw 'javac' }
$classes = @(Get-ChildItem -Recurse "$out\classes" -Filter *.class | ForEach-Object FullName)
& "$bt\d8.bat" --release --min-api 28 --lib $jar --output "$out\dex" @classes
if ($LASTEXITCODE) { throw 'd8' }

# Nouvelle archive : entrées de aapt2 recopiées telles quelles (resources.arsc reste non compressé) + classes.dex
python -I -c "import sys,zipfile; s=zipfile.ZipFile(sys.argv[1]); d=zipfile.ZipFile(sys.argv[2],'w'); [d.writestr(i, s.read(i), compress_type=i.compress_type) for i in s.infolist()]; d.write(sys.argv[3],'classes.dex',compress_type=zipfile.ZIP_DEFLATED); d.close()" "$out\base.apk" "$out\unaligned.apk" "$out\dex\classes.dex"
if ($LASTEXITCODE) { throw 'zip' }
& "$bt\zipalign.exe" -p -f 4 "$out\unaligned.apk" "$out\aligned.apk"
if ($LASTEXITCODE) { throw 'zipalign' }

$keys = Join-Path $env:USERPROFILE '.boxstreamz'
$ks = Join-Path $keys 'android-release.jks'
$passFile = Join-Path $keys 'android-release.pass'
if (-not (Test-Path $ks)) {
    $null = New-Item -ItemType Directory -Force $keys
    $pass = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 32 | ForEach-Object { [char]$_ })
    [IO.File]::WriteAllText($passFile, $pass)
    & keytool -genkeypair -keystore $ks -storepass $pass -keypass $pass -alias boxstreamz -keyalg RSA -keysize 4096 `
        -validity 10000 -dname 'CN=BoxStreamz' 2>&1 | Out-Null
    if ($LASTEXITCODE) { throw 'keytool' }
}
$pass = [IO.File]::ReadAllText($passFile).Trim()
$apk = Join-Path $repo "dist\BoxStreamz-$version.apk"
$null = New-Item -ItemType Directory -Force (Split-Path $apk)
$env:BX_KS_PASS = $pass
& "$bt\apksigner.bat" sign --ks $ks --ks-pass env:BX_KS_PASS --ks-key-alias boxstreamz --out $apk "$out\aligned.apk"
Remove-Item Env:BX_KS_PASS
if ($LASTEXITCODE) { throw 'apksigner' }
& "$bt\apksigner.bat" verify $apk 2>&1 | Where-Object { $_ -notmatch 'header mismatch|^\s*$' }
if ($LASTEXITCODE) { throw 'verify' }
Write-Output $apk
