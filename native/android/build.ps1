$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
Set-Location "$PSScriptRoot/../.tools/mobile"
javac -encoding UTF-8 --release 11 -cp "android.jar;socket.jar;classes.jar;log.jar" -d out ../../android/*.java
jar cf phone.jar -C out .
java -cp r8.jar com.android.tools.r8.D8 --min-api 29 --output . --lib android.jar phone.jar classes.jar socket.jar log.jar
./aapt2.exe compile --dir ../../android/res -o resources.zip
./aapt2.exe link resources.zip -I android.jar --manifest ../../android/AndroidManifest.xml -o base.apk
New-Item -ItemType Directory -Force lib | Out-Null
Copy-Item jni/arm64-v8a lib -Recurse -Force
jar uf base.apk classes.dex lib
if(!(Test-Path debug.p12)){
 $secret=[Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(24))
 ConvertTo-SecureString $secret -AsPlainText -Force | ConvertFrom-SecureString | Set-Content pass.dpapi
 $env:LAN_SIGN=$secret
 keytool -genkeypair -keystore debug.p12 -storepass:env LAN_SIGN -alias lan -keyalg RSA -keysize 3072 -validity 3650 -dname "CN=LAN Webcam Local"
}else{
 $env:LAN_SIGN=[Net.NetworkCredential]::new('',((Get-Content pass.dpapi) | ConvertTo-SecureString)).Password
}
try{java -cp sign.jar ../../android/tools/Sign.java}finally{Remove-Item Env:LAN_SIGN}
./aapt2.exe dump badging ../../assets/LAN-Webcam-0.4.0.apk | Select-String 'package:|sdkVersion|native-code'
