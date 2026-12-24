package br.lanwebcam.studio;
import android.content.*;
import android.security.keystore.*;
import android.util.Base64;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import java.security.KeyStore;
import java.nio.charset.StandardCharsets;

final class Trusted {
  private static final String NAME="lan-pc-v1";
  static SharedPreferences prefs(Context c){return c.getSharedPreferences(NAME,0);}
  static SecretKey key() throws Exception {
    KeyStore ks=KeyStore.getInstance("AndroidKeyStore");
    ks.load(null);
    if(ks.containsAlias(NAME))return (SecretKey)ks.getKey(NAME,null);
    KeyGenerator gen=KeyGenerator.getInstance("AES","AndroidKeyStore");
    gen.init(new KeyGenParameterSpec.Builder(NAME,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
      .setBlockModes("GCM").setEncryptionPaddings("NoPadding").setKeySize(256).build());
    return gen.generateKey();
  }
  static void save(Context c,String ip,String fp,String token)throws Exception{
    Cipher enc=Cipher.getInstance("AES/GCM/NoPadding");
    enc.init(Cipher.ENCRYPT_MODE,key());
    enc.updateAAD((ip+"|"+fp).getBytes(StandardCharsets.UTF_8));
    byte[] data=enc.doFinal(token.getBytes(StandardCharsets.UTF_8));
    prefs(c).edit().putString("ip",ip).putString("fp",fp)
      .putString("iv",Base64.encodeToString(enc.getIV(),2)).putString("data",Base64.encodeToString(data,2)).apply();
  }
  static String load(Context c,String ip,String fp)throws Exception{
    SharedPreferences p=prefs(c);
    Cipher dec=Cipher.getInstance("AES/GCM/NoPadding");
    dec.init(Cipher.DECRYPT_MODE,key(),new GCMParameterSpec(128,Base64.decode(p.getString("iv",""),2)));
    dec.updateAAD((ip+"|"+fp).getBytes(StandardCharsets.UTF_8));
    return new String(dec.doFinal(Base64.decode(p.getString("data",""),2)),StandardCharsets.UTF_8);
  }
}

