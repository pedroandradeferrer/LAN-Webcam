package br.lanwebcam.studio;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
final class Discovery {
 static String find(String identity,String fallback){
   if(identity.length()!=64)return fallback;
   try(DatagramSocket socket=new DatagramSocket()){
     socket.setBroadcast(true);
     String request="LANWC1 "+identity;
     byte[] data=request.getBytes(StandardCharsets.US_ASCII);
     for(NetworkInterface iface:Collections.list(NetworkInterface.getNetworkInterfaces())){
       if(!iface.isUp()||iface.isLoopback()||iface.isVirtual())continue;
       for(InterfaceAddress a:iface.getInterfaceAddresses()){
         if(a.getBroadcast()!=null&&a.getAddress().isSiteLocalAddress())
           socket.send(new DatagramPacket(data,data.length,a.getBroadcast(),8274));
       }
     }
     socket.setSoTimeout(1300);
     DatagramPacket reply=new DatagramPacket(new byte[128],128);
     socket.receive(reply);
     String result=new String(reply.getData(),0,reply.getLength(),StandardCharsets.US_ASCII);
     String host=reply.getAddress().getHostAddress();
     if(reply.getAddress().isSiteLocalAddress()&&result.equals(request+" "+host))return host;
   }catch(Exception ignored){}
   return fallback;
 }
}

