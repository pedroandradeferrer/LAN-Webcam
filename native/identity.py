import datetime as dt
import hashlib, ipaddress, os, secrets, ssl, tempfile
from pathlib import Path
import win32crypt
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization as ser
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID

class Identity:
    def __init__(self, ip, folder=None):
        self.root=folder or Path(os.environ['LOCALAPPDATA'])/'LanWebcamNative'
        self.root.mkdir(parents=True,exist_ok=True)
        self.obs=self.read('obs')
        if not self.obs:
            self.obs=secrets.token_urlsafe(32)
            self.save('obs',self.obs)
        self.trust=self.read('trusted')
        self.fixed=self.read('pin')
        pem=self.read('key')
        if not pem:
            key=rsa.generate_private_key(public_exponent=65537,key_size=2048)
            pem=key.private_bytes(ser.Encoding.PEM,ser.PrivateFormat.PKCS8,ser.NoEncryption()).decode()
            self.save('key',pem)
        key=ser.load_pem_private_key(pem.encode(),None)
        self.id=hashlib.sha256(key.public_key().public_bytes(ser.Encoding.DER,ser.PublicFormat.SubjectPublicKeyInfo)).hexdigest().upper()
        now=dt.datetime.now(dt.timezone.utc)
        name=x509.Name([x509.NameAttribute(NameOID.COMMON_NAME,'LAN Webcam 0.4')])
        cert=(x509.CertificateBuilder().subject_name(name).issuer_name(name).public_key(key.public_key())
              .serial_number(x509.random_serial_number()).not_valid_before(now-dt.timedelta(minutes=10))
              .not_valid_after(now+dt.timedelta(days=365))
              .add_extension(x509.SubjectAlternativeName([x509.IPAddress(ipaddress.ip_address(ip))]),False)
              .sign(key,hashes.SHA256()))
        self.fingerprint=cert.fingerprint(hashes.SHA256()).hex().upper()
        self.tls=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        with tempfile.TemporaryDirectory(dir=self.root) as d:
            password=secrets.token_bytes(32).hex()
            path=Path(d)/'server.pem'
            path.write_bytes(cert.public_bytes(ser.Encoding.PEM)+key.private_bytes(ser.Encoding.PEM,ser.PrivateFormat.PKCS8,ser.BestAvailableEncryption(password.encode())))
            self.tls.load_cert_chain(path,password=password)

    def save(self,name,value):
        path=self.root/name
        tmp=path.with_suffix('.tmp')
        tmp.write_bytes(win32crypt.CryptProtectData(value.encode(),None,None,None,None,1))
        tmp.replace(path)

    def read(self,name):
        path=self.root/name
        return win32crypt.CryptUnprotectData(path.read_bytes(),None,None,None,1)[1].decode() if path.exists() else ''

