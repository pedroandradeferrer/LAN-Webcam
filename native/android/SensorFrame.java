package org.webrtc;

// Same sensor transform as Camera2Session in the bundled WebRTC AAR.
public final class SensorFrame {
  public static void deliver(VideoFrame input,CapturerObserver sink,boolean front,int sensor,int display,int offset){
    VideoFrame.TextureBuffer corrected=CameraSession.createTextureBufferWithModifiedTransformMatrix(
        (TextureBufferImpl)input.getBuffer(),front,-sensor);
    VideoFrame output=new VideoFrame(corrected,(360+sensor+(front?display:-display)+offset)%360,input.getTimestampNs());
    try{sink.onFrameCaptured(output);}finally{output.release();}
  }
}

