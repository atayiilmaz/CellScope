# CellScope 0.2.0

**Geliştirici • [Ata Berk Yılmaz](https://github.com/atayiilmaz)**

SIM kartlı 4G/5G modemler için yerel bağlantı ölçüm aracı. Modemin ve iki internet hedefinin gecikmesini aynı anda izle. Hücre bilgisi sunan modemlerde kimlik değişimlerini ping sıçramalarıyla karşılaştır.

## Başlangıç

Arşivi yazma iznin olan bir klasöre çıkar. Yönetici yetkisi gerekmez. Program Türkçe ve terminal tabanlıdır. Hazır derlemeler imzasızdır. İşletim sistemin engellerse kaynak koddan derleyebilirsin.

| Sistem | Çalıştırma |
|---|---|
| Windows x64 | cellscope.exe dosyasını aç |
| macOS Apple Silicon (M1, M2 ve sonrası) | Terminalde klasöre geç, `./cellscope` çalıştır |
| macOS Intel | Intel arşivindeki `./cellscope` dosyasını çalıştır |
| Linux x64 | Klasörde `./cellscope` çalıştır. iputils ping ve otomatik adres için iproute2 gerekir |

Linux veya macOS'ta çalıştırma izni eksikse `chmod +x cellscope` kullan. Debian/Ubuntu paketleri `iputils-ping` ve `iproute2`. Windows'ta PowerShell otomatik adres tespiti içindir.

1. Modem adresini doğrula. VPN, mesh veya ikinci router varsa varsayılan ağ geçidi farklı olabilir. Gerekirse modemin erişilebilir özel IPv4 adresini gir.
2. Boşta 300 saniye, sonra oyunda 600 saniye ölç. Her çalıştırmada yeni kayıt açılır. Modem konumunu değiştirirsen bağlantının oturmasını bekle.
3. Genel ölçüm için Enter, ZTE için 1, Huawei HiLink için 2 seç. Yalnızca kendi modemin için uygun seçeneği kullan.
4. Özet için ölçümün tamamlanmasını bekle. Ctrl+C özet olmadan çıkar. Kayıtlar çalışılan klasörde cellscope-*.csv adıyla saklanır.

## Uyumluluk

| Seçim | Gereksinim | Durum |
|---|---|---|
| Genel | Erişilebilir yerel IPv4 modem, ICMP yanıtları | Marka ve operatörden bağımsız. Modem ICMP engellerse dış ölçümler sürebilir |
| ZTE | goform durum sorgusu, JSON | Deneysel. Turkcell MC8520B dahil fiziksel cihaz doğrulaması bekliyor |
| Huawei HiLink | /api/device/signal, XML | Deneysel. Örnek yanıtla test edildi |

Modem sorgusu beş ölçümde bir, sade HTTP üzerinden yapılır. Giriş, HTTPS, yönlendirme veya özel oturum isteyen yazılımlar desteklenmez. İlk sorguda tanınan alan yoksa yalnızca ping sürer. USB modem, seri port, MBIM veya QMI bağlantısı için doğrudan sürücü bulunmuyor. Uygulama bandı veya hücreyi kilitlemez, ayar değiştirmez ve VPN kurmaz.

## Kayıtları yorumlama

- unix_s örnek başlangıcının Unix zamanıdır. Yaklaşık saniyede bir ölçüm yapılır. Boş gecikme alanı geçerli yanıt alınamadığını, 0 ise 1 ms altına yuvarlanabilen süreyi belirtir. Zaman aşımı Windows'ta 850 ms, diğer platformlarda yaklaşık 1 saniyedir.
- Medyan tipik gecikmeyi, p95 yanıtların %95'inin altında veya eşit olduğu süreyi gösterir. Ardışık fark peş peşe başarılı RTT ölçümlerinin ortalama mutlak farkıdır.
- Modem sabitken iki dış hedef de yükseliyorsa mobil bağlantıyı ve internet yolunu incele. Üçü de yükseliyorsa yerel bağlantıyı ve modem yükünü kontrol et. ICMP yanıtları CS2 sunucusunun gecikmesini veya oyun paketlerinin kaybını doğrudan ölçmez.
- radio_sample=1 okuma denemesidir. cell_change=1 en az bir hücre kimliğinin son geçerli örneğe göre değiştiğini belirtir. 0 değişim gözlenmediği anlamına gelir. Veri yokken aynı hücrede kalındığı sonucuna varılamaz. Hücre değişimi her zaman baz istasyonu değişimi anlamına gelmez.
- Sinyal değerleri cihazın ilettiği biçimdedir. HiLink rsrp, rsrq, sinr alanları LTE sütunlarına eşlenir. Firmware ve ağ moduna göre doğrula.

## Gizlilik

Ölçümler sadece yerel CSV'ye kaydedilir. Ham hücre kimlikleri bellekte karşılaştırılır. Eski CSV şeması için iki kimlik sütunu boş bırakılır. Dış ICMP hedefleri 1.1.1.1 ve 8.8.8.8 kaynak IP adresini görür. Modem parolası gerekmez. Sorun bildirirken özel verileri, oturumları veya tam modem yanıtını paylaşma.

## Kaynaktan çalıştırma

Rust 1.88 veya sonrası ve platformun derleme araçları gerekir.

```sh
cargo test --locked
cargo run --release --locked
```

Yeni modem desteği için CONTRIBUTING.md dosyasına bak. GitHub Actions üç işletim sisteminde test ve derleme yapacak şekilde hazırlandı. Yayından önce lisans seç ve paketleri gerçek cihazlarda doğrula.
