$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/../.tools/mobile"
$m='https://repo.maven.apache.org/maven2'
$g='https://dl.google.com/dl/android/maven2/com/android/tools'
$items=@{
 'rtc.aar'="$m/io/github/webrtc-sdk/android/150.7871.10/android-150.7871.10.aar"
 'android.jar'="$m/org/robolectric/android-all/15-robolectric-12650502/android-all-15-robolectric-12650502.jar"
 'socket.jar'="$m/org/java-websocket/Java-WebSocket/1.6.0/Java-WebSocket-1.6.0.jar"
 'log.jar'="$m/org/slf4j/slf4j-api/2.0.16/slf4j-api-2.0.16.jar"
 'r8.jar'="$g/r8/9.6.3/r8-9.6.3.jar"
 'aapt.zip'="$g/build/aapt2/8.7.3-12006047/aapt2-8.7.3-12006047-windows.jar"
 'sign.jar'="$g/build/apksig/8.7.3/apksig-8.7.3.jar"
}
foreach($item in $items.GetEnumerator()){
 $name=$item.Key
 if(!(Test-Path $name)){Invoke-WebRequest $item.Value -OutFile "$name.part"; Move-Item "$name.part" $name}
 Write-Output "$name $((Get-FileHash $name).Hash)"
}
jar xf rtc.aar
jar xf aapt.zip

