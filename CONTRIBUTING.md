# Modem desteğine katkı

1. Marka, model, yazılım sürümü, işletim sistemi ve hangi alanların okunabildiğini belirt. Parola, IMEI, IMSI, SIM numarası, konum, IP adresi, hücre kimliği veya oturum bilgisi gönderme.
2. src/modem.rs dosyasında Driver türüne modeli ekle. path yalnızca durum okuyan yolu döndürmeli. decode tanınan alanları KEYS sırasına dönüştürmeli. Eksik alanları boş bırak. Yeni anahtar eklerken hücre kimliklerinin dışarı yazılmadığını doğrula.
3. src/main.rs seçim menüsünü ve README uyumluluk tablosunu güncelle. Giriş sayfası, eksik sinyal, hata ve başarılı yanıt için sentetik örneklerle test yaz.
4. cargo fmt ve cargo test --locked çalıştır. Fiziksel doğrulama yapılmamışsa desteği deneysel olarak işaretle.
