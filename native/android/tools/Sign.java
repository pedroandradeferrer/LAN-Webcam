import com.android.apksig.*;
import java.io.*;
import java.security.*;
import java.security.cert.X509Certificate;
import java.util.*;
class Sign{
 public static void main(String[] args)throws Exception{
   char[] password=System.getenv("LAN_SIGN").toCharArray();
   KeyStore store=KeyStore.getInstance(new File("debug.p12"),password);
   var signer=new ApkSigner.SignerConfig.Builder("lan",(PrivateKey)store.getKey("lan",password),List.of((X509Certificate)store.getCertificate("lan"))).build();
   File file=new File("../../assets/LAN-Webcam-0.4.0.apk");
   new ApkSigner.Builder(List.of(signer)).setInputApk(new File("base.apk")).setOutputApk(file).setV1SigningEnabled(false).setV4SigningEnabled(false).build().sign();
   var result=new ApkVerifier.Builder(file).build().verify();
   if(!result.isVerified())throw new Exception(result.getErrors().toString());
   System.out.println("APK verified v2="+result.isVerifiedUsingV2Scheme()+" v3="+result.isVerifiedUsingV3Scheme());
 }
}



