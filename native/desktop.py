import sys, time, threading, json, ipaddress, os
import guard
if __name__=='__main__':
    guard.bootstrap()
    # Limit numerical worker pools in this process before loading NumPy.
    for key in ('OPENBLAS_NUM_THREADS','OMP_NUM_THREADS','MKL_NUM_THREADS','BLIS_NUM_THREADS'):
        os.environ[key]='1'
    guard.checkpoint('bootstrap')
import ifaddr,qrcode
from PySide6.QtCore import Qt,Signal,QTimer,QObject,QLockFile,QStandardPaths
from PySide6.QtGui import QPixmap,QImage,QIcon,QAction
from PySide6.QtWidgets import (QApplication,QMainWindow,QWidget,QFrame,QLabel,QPushButton,
    QCheckBox,QSlider,QComboBox,QVBoxLayout,QHBoxLayout,QScrollArea,QSystemTrayIcon,
    QMenu,QMessageBox,QInputDialog,QSizePolicy)
guard.checkpoint('qt')
from media import ASSETS
guard.checkpoint('media')
from engine import Engine
guard.checkpoint('webrtc')

def label(text='',style='',wrap=False):
    w=QLabel(text);w.setTextFormat(Qt.PlainText);w.setObjectName(style);w.setWordWrap(wrap)
    return w

def button(text,fn,style=''):
    b=QPushButton(text);b.setObjectName(style);b.clicked.connect(lambda:fn())
    b.setCursor(Qt.PointingHandCursor)
    return b

def panel(width=0):
    p=QFrame();p.setObjectName('panel')
    if width:p.setFixedWidth(width)
    box=QVBoxLayout(p);box.setContentsMargins(18,20,18,20);box.setSpacing(12)
    return p,box

def combo(items,fn,initial=0):
    c=QComboBox();c.addItems(items);c.setCurrentIndex(initial);c.currentIndexChanged.connect(fn)
    return c

def row(*items):
    layout=QHBoxLayout()
    for item in items:
        if item is None:layout.addStretch()
        else:layout.addWidget(item)
    return layout

class Bridge(QObject):
    signal=Signal(str,object)
    frame=None
    def push(self,name,data):
        if name=='image':self.frame=data
        else:self.signal.emit(name,data)

class Window(QMainWindow):
    exiting=False
    def __init__(self,cidr):
        super().__init__()
        self.setWindowTitle('LAN Webcam   •   0.4.4')
        self.resize(1240,756);self.setMinimumSize(1020,680)
        self.bridge=Bridge();self.bridge.signal.connect(self.update_event)
        self.engine=Engine(cidr,self.bridge.push)
        self.thread=threading.Thread(target=self.engine.run,daemon=True)
        self.busy=False;self.last=None
        root=QWidget();self.setCentralWidget(root)
        page=QVBoxLayout(root);page.setContentsMargins(22,16,22,18);page.setSpacing(16)
        logo=label();logo.setPixmap(QPixmap(str(ASSETS/'icon.png')).scaledToHeight(46,Qt.SmoothTransformation))
        self.badge=label('●   Iniciando','tag')
        page.addLayout(row(logo,label('LAN Webcam','title'),label('  0.4.4    /    WINDOWS','section'),None,self.badge))
        body=QHBoxLayout();body.setSpacing(16);page.addLayout(body,1)

        side,left=panel(230);body.addWidget(side)
        left.addWidget(label('DISPOSITIVOS','section'))
        self.device=label('Aguardando celular','',True);left.addWidget(self.device)
        self.detail=label('Abra o app 0.4 no Android.','muted',True);left.addWidget(self.detail)
        left.addSpacing(10)
        left.addWidget(label('ENDEREÇO DO PC','section'))
        left.addWidget(label(self.engine.ip,'title'))
        self.timerLabel=label('PIN','section');left.addWidget(self.timerLabel)
        self.pin=label('—','pin');self.pin.setTextInteractionFlags(Qt.TextSelectableByMouse);left.addWidget(self.pin)
        self.renew=button('Gerar novo PIN',lambda:self.cmd('renew'));left.addWidget(self.renew)
        self.fixed=QCheckBox('PIN permanente');self.fixed.clicked.connect(lambda:self.cmd('fixed'));left.addWidget(self.fixed)
        left.addWidget(button('Ver certificado SHA-256',self.certificate,'link'))
        self.forget=button('Revogar autorização',lambda:self.cmd('forget'),'link');left.addWidget(self.forget);self.forget.hide()
        left.addStretch()
        self.stop=button('Desconectar',lambda:self.cmd('stop'),'stop');left.addWidget(self.stop);self.stop.hide()
        has_apk=(ASSETS/'LAN-Webcam-0.4.0.apk').is_file()
        if has_apk:left.addWidget(button('Baixar APK 0.4.0',self.show_qr,'primary'))
        center=QVBoxLayout();center.setSpacing(12);body.addLayout(center,1)
        self.screen=label('','screen');self.screen.setAlignment(Qt.AlignCenter)
        self.screen.setSizePolicy(QSizePolicy.Ignored,QSizePolicy.Ignored)
        stack=QVBoxLayout(self.screen);stack.setAlignment(Qt.AlignCenter)
        self.welcome=QWidget();self.welcome.setStyleSheet('background:transparent')
        intro=QVBoxLayout(self.welcome);intro.setSpacing(14);intro.setAlignment(Qt.AlignCenter)
        self.qr=label();self.qr.setAlignment(Qt.AlignCenter)
        code=qrcode.make('https://'+self.engine.ip+':8273/LAN-Webcam-0.4.0.apk',box_size=5,border=3).convert('RGB')
        self.qr.setPixmap(QPixmap.fromImage(QImage(code.tobytes(),*code.size,code.width*3,QImage.Format_RGB888).copy()))
        if has_apk:intro.addWidget(self.qr)
        for t,s in [('Instale o app no Android' if has_apk else 'Abra o LAN Webcam 0.4.0 no Android','title'),('Leia o QR para baixar o APK 0.4.0.' if has_apk else 'Esta prévia para Windows requer o APK já instalado.','muted'),('Depois, digite o IP e o PIN exibidos à esquerda.','muted')]:
            l=label(t,s);l.setAlignment(Qt.AlignCenter);intro.addWidget(l)
        stack.addWidget(self.welcome)
        center.addWidget(self.screen,1)
        self.stats=label('Sem vídeo','muted');self.health=label('','muted')
        center.addLayout(row(self.stats,None,self.health))
        self.notice=label('','muted',True);self.notice.hide();center.addWidget(self.notice)
        self.invite,box=panel();self.invite.hide();center.addWidget(self.invite)
        self.request=label('');box.addWidget(self.request)
        box.addLayout(row(button('Recusar',lambda:self.cmd('accept',0)),button('Aceitar',lambda:self.cmd('accept',1)),button('Aceitar e lembrar',lambda:self.cmd('accept',2),'primary')))
        bottom,output=panel();center.addWidget(bottom)
        self.obs=label('OBS   /   Fonte desconectada','muted')
        output.addLayout(row(self.obs,None,button('Copiar URL para OBS',self.copy,'primary')))
        output.addWidget(label('No OBS, adicione uma fonte Navegador com esta URL.','muted',True))

        area=QScrollArea();body.addWidget(area);area.setWidgetResizable(True);area.setFixedWidth(265)
        content=QWidget();content.setObjectName('content');area.setWidget(content)
        settings=QVBoxLayout(content);settings.setContentsMargins(16,20,16,16);settings.setSpacing(12)
        settings.addWidget(label('CONFIGURAÇÕES','section'))
        settings.addWidget(label('Fundo'))
        settings.addWidget(combo(['Original','Desfocar ambiente','Remover fundo'],lambda i:self.cmd('effect',i)))
        settings.addWidget(label('Limite de bitrate'))
        settings.addWidget(combo(['1,5 Mbps','3,5 Mbps','6 Mbps','10 Mbps'],lambda i:self.cmd('rate',[1500,3500,6000,10000][i]),3))
        settings.addSpacing(6);settings.addWidget(label('CÂMERA','section'))
        self.manual=QCheckBox('Configuração manual');self.manual.setEnabled(False)
        self.manual.clicked.connect(lambda checked:self.adjust('manual',int(checked)))
        settings.addWidget(self.manual)
        self.help=label('Automático por padrão. As opções da lente aparecem ao conectar.','muted',True);settings.addWidget(self.help)
        self.controls=QVBoxLayout();self.controls.setSpacing(10);settings.addLayout(self.controls)
        settings.addStretch()
        settings.addWidget(button('Minimizar para a bandeja',self.hide))
        self.tray=QSystemTrayIcon(self.windowIcon(),self);self.tray.setToolTip('LAN Webcam 0.4.4')
        menu=QMenu(self);menu.addAction('Abrir LAN Webcam',self.restore);menu.addAction('Encerrar',self.close)
        self.tray.setContextMenu(menu);self.tray.activated.connect(lambda reason:self.restore() if reason==QSystemTrayIcon.ActivationReason.Trigger else None)
        self.tray.show()
        self.timer=QTimer(self);self.timer.timeout.connect(self.tick);self.timer.start(30)
        self.thread.start()

    def restore(self):
        self.showNormal();self.raise_();self.activateWindow()

    def cmd(self,name,value=None):
        if self.engine.loop.is_running():self.engine.command(name,value)
    def adjust(self,k,v):self.cmd('adjust',(k,v))
    def certificate(self):
        h=self.engine.keys.fingerprint
        QMessageBox.information(self,'Certificado do PC','Compare com o Android antes de aceitar.\n\n'+'\n'.join(h[i:i+16] for i in range(0,64,16)))
    def show_qr(self):
        m=QMessageBox(self);m.setWindowTitle('Android 0.4.0');m.setIconPixmap(self.qr.pixmap())
        m.setText('Baixe o APK na mesma rede.\nConfira o certificado antes de instalar.');m.exec()
    def copy(self):
        QApplication.clipboard().setText(self.engine.url)
        self.alert('URL local copiada. Use apenas na fonte do OBS neste PC.')
    def alert(self,text):
        self.notice.setText(text);self.notice.show()
    def tick(self):
        if not self.busy and not self.fixed.isChecked():
            left=max(0,int(self.engine.deadline-time.monotonic()+1))
            self.timerLabel.setText(f'PIN   /   {left} s' if left else 'PIN EXPIRADO')
            if not left:self.pin.setText('—')
        visible=self.isVisible() and not self.isMinimized()
        self.engine.preview_visible=visible
        if not visible:
            if self.last is not None:self.screen.clear()
            self.bridge.frame=self.last=None
            return
        frame=self.bridge.frame
        if frame is None or frame is self.last:return
        self.last=frame
        h,w,n=frame.shape
        if not frame.flags.c_contiguous:frame=frame.copy()
        image=QImage(frame.data,w,h,frame.strides[0],QImage.Format_RGB888 if n==3 else QImage.Format_RGBA8888)
        if image.isNull():raise MemoryError()
        self.welcome.hide()
        self.screen.setPixmap(QPixmap.fromImage(image.scaled(self.screen.size(),Qt.KeepAspectRatio,Qt.SmoothTransformation)))
        if self.badge.text()!='●   Ao vivo':self.badge.setText('●   Ao vivo')

    def clear_controls(self):
        while self.controls.count():self.controls.takeAt(0).widget().deleteLater()
    def populate(self,m):
        self.clear_controls();self.manual.setEnabled(True);self.manual.setChecked(m.get('mode')=='manual')
        v=json.loads(m['values']);options=json.loads(m['options'])
        self.help.setText('Captura   '+str(v.get('capture','')))
        names={'lens':'Lente','profile':'Resolução e FPS','rotation':'Rotação adicional','zoom':'Zoom','ev':'Exposição','focus':'Foco (-1 automático)','iso':'ISO (0 automático)','ms':'Tempo em ms','wb':'Balanço de branco'}
        white=['','Automático','Incandescente','Fluorescente','Fluorescente quente','Luz do dia','Nublado','Crepúsculo','Sombra']
        for key,title in names.items():
            if key not in options:continue
            opts=options[key];val=v.get(key)
            text=label(title,'muted');self.controls.addWidget(text)
            if isinstance(opts,list):
                if not opts:continue
                values=list(map(str,opts))
                labels=[white[int(x)] if key=='wb' and x in '12345678' and len(x)==1 else x for x in values]
                ctrl=combo(labels,lambda i,k=key,a=values:self.adjust(k,a[i]),values.index(str(val)) if str(val) in values else 0)
            else:
                ctrl=QSlider(Qt.Horizontal)
                scale=10 if opts['step']<1 else 1
                ctrl.setRange(round(opts['min']*scale),round(opts['max']*scale));ctrl.setValue(round(val*scale))
                text.setText(f'{title}   {val}')
                ctrl.valueChanged.connect(lambda x,t=text,n=title,s=scale:t.setText(f'{n}   {x/s:g}'))
                ctrl.sliderReleased.connect(lambda k=key,c=ctrl,s=scale:self.adjust(k,f'{c.value()/s:g}'))
            self.controls.addWidget(ctrl)

    def update_event(self,name,data):
        if name=='pause':
            self.pin.setText('—')
            self.badge.setText('Aguardando memória')
            self.alert('Conexões pausadas. O receptor volta a ficar disponível abaixo de 480 MiB.')
            self.fixed.setEnabled(False);self.renew.setEnabled(False)
        elif name=='pin':
            self.fixed.setEnabled(True);self.renew.setEnabled(True)
            pin,fixed,trust=data;self.fixed.setChecked(fixed);self.pin.setText(pin)
            self.timerLabel.setText('PIN PERMANENTE' if fixed else 'PIN')
            self.forget.setVisible(trust)
            self.badge.setText('●   Disponível')
        elif name in ('request','connecting'):
            self.busy=True;self.pin.setText('••••••');self.timerLabel.setText('SESSÃO')
            self.stop.show();self.renew.setEnabled(False);self.fixed.setEnabled(False)
            self.invite.setVisible(name=='request')
            if name=='request':self.restore()
            self.request.setText('Autorizar o celular em '+data+'?')
            self.device.setText('Android');self.detail.setText(data);self.notice.hide()
            self.badge.setText('●   Aguardando aceite' if name=='request' else '●   Conectando')
        elif name=='end':
            self.busy=False;self.screen.clear();self.bridge.frame=self.last=None;self.welcome.show()
            self.clear_controls();self.manual.setChecked(False);self.manual.setEnabled(False)
            self.help.setText('Conecte para ver os controles.');self.device.setText('Aguardando celular')
            self.detail.setText('Abra o app 0.4 no Android.');self.invite.hide();self.stop.hide()
            self.fixed.setEnabled(True);self.renew.setEnabled(True)
            self.stats.setText('Sem vídeo');self.health.clear()
        elif name=='controls':
            try:self.populate(data)
            except (ValueError,KeyError,TypeError,IndexError,OverflowError):self.alert('Controles indisponíveis')
        elif name=='health':
            try:
                p=int(data['percent']);temp=int(data['temp'])/10
                charging={2:'Carregando',5:'Carga completa'}.get(int(data.get('charge',0)),'Na tomada' if int(data.get('power',0)) else 'Bateria')
                self.health.setText((f'{charging}   {p}%' if 0<=p<=100 else '')+(f'    {temp:.1f} °C' if temp>0 else ''))
            except (ValueError,TypeError,KeyError):pass
        elif name=='obs':self.obs.setText('OBS   /   Fonte conectada' if data else 'OBS   /   Fonte desconectada')
        elif name=='stats':self.stats.setText(data)
        elif name=='unsupported':self.alert('A câmera recusou o ajuste.')
        elif name=='fault':
            self.timer.stop()
            self.pin.setText('—')
            self.invite.hide()
            self.centralWidget().setEnabled(False)
            self.bridge.frame=self.last=None
            self.screen.clear()
            self.badge.setText("Sessão bloqueada")
            self.alert(data+" • Encerre o receptor.")
        elif name=='error':self.alert(data)

    def closeEvent(self,event):
        self.timer.stop();self.tray.hide()
        if self.engine.loop.is_running():self.engine.loop.call_soon_threadsafe(self.engine.loop.stop)
        self.thread.join(4)
        QApplication.quit()

def networks():
    return [f'{ip.ip}/{ip.network_prefix}' for a in ifaddr.get_adapters() for ip in a.ips if ip.is_IPv4 and
            any(ipaddress.ip_address(ip.ip) in ipaddress.ip_network(net) for net in ['192.168.0.0/16','10.0.0.0/8','172.16.0.0/12'])]

def main():
    app=QApplication(sys.argv);app.setStyle('Fusion')
    app.setWindowIcon(QIcon(str(ASSETS/'icon.png')))
    app.setStyleSheet((ASSETS/'night.qss').read_text(encoding='utf-8-sig'))
    lock=QLockFile(os.path.join(os.environ['LOCALAPPDATA'],'LanWebcam04.lock'))
    if not lock.tryLock(100):
        QMessageBox.information(None,'LAN Webcam','Já está aberto. Confira a bandeja do Windows.');return
    choices=['127.0.0.1/32'] if '--check' in sys.argv else networks()
    if not choices:
        QMessageBox.warning(None,'LAN Webcam','Conecte-se a uma rede privada e abra novamente.');return
    cidr=choices[0]
    if len(choices)>1:
        cidr,ok=QInputDialog.getItem(None,'Rede local','Escolha o IP do PC',choices,0,False)
        if not ok:return
    guard.checkpoint('application')
    w=Window(cidr);w.show()
    guard.checkpoint('window')
    watchdog=guard.supervise(w.engine.loop) if not w.engine.loop.is_closed() else None
    def fail(kind,error,tb):
        guard.record('desktop',error)
        if w.engine.loop.is_running():
            import asyncio
            asyncio.run_coroutine_threadsafe(w.engine.stop_video(error,'desktop'),w.engine.loop)
    sys.excepthook=fail
    threading.excepthook=lambda args:fail(args.exc_type,args.exc_value,args.exc_traceback)
    if '--check' in sys.argv:
        def verify_media():
            import av,cv2
            from media import Effects
            fx=Effects()
            try:
                image=cv2.resize(cv2.imread(str(ASSETS/'icon.png')),(1920,1080))
                frame=av.VideoFrame.from_ndarray(image,format='bgr24').reformat(format='yuv420p')
                for mode in (0,1,2):
                    output,packet=fx.render(frame.to_ndarray(format='bgr24'),mode,True,0)
                    if len(packet)<=4 or bool(int.from_bytes(packet[:4],'little'))!=(mode==2):
                        raise ValueError('Invalid output')
                    if guard.usage()>=guard.SOFT:raise MemoryError()
            finally:fx.close()
        def check():
            try:
                guard.checkpoint('idle')
                if w.engine.video_fault or guard.usage()>=guard.SOFT:raise MemoryError()
                verify_media()
                guard.checkpoint('effects')
            except Exception as exc:
                guard.record('check.media',exc)
                w.close()
                app.exit(2)
                return
            failed=w.engine.video_fault or not w.thread.is_alive() or not w.engine.pin or w.grab().isNull()
            w.close()
            app.exit(int(failed or w.thread.is_alive()))
        QTimer.singleShot(10000,check)
    result=app.exec()
    if w.thread.is_alive():
        w.thread.join(8)
        if w.thread.is_alive():
            guard.record('shutdown.timeout',TimeoutError())
            os._exit(72)
    if watchdog:watchdog.set()
    return result
if __name__=='__main__':sys.exit(main())
