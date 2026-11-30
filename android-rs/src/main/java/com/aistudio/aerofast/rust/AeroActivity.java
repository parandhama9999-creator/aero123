package com.aistudio.aerofast.rust;

import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.database.Cursor;
import android.net.Uri;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.speech.RecognizerIntent;
import android.util.Base64;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.ArrayList;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * The app is Rust (libaerofast_app.so, loaded by NativeActivity). This class holds only what Android offers to Java
 * alone: activity results (speech, file picker, camera), the share sheet, the clipboard and the Keystore. Rust calls
 * these methods through JNI and gets results back through {@link #onResult}.
 */
public class AeroActivity extends NativeActivity {
    /** Implemented in Rust (registered at start-up). kind: 0 cancelled, 1 text, 2 file. */
    static native void onResult(int request, int kind, String text, String mime, byte[] data);

    private static final int REQ_SPEECH = 1, REQ_FILE = 2, REQ_CAMERA = 3;
    private int pendingSpeech = -1, pendingFile = -1, pendingCamera = -1;
    private File cameraFile;

    // --- Share and clipboard ---

    public void shareText(String subject, String text) {
        runOnUiThread(() -> {
            Intent i = new Intent(Intent.ACTION_SEND);
            i.setType("text/plain");
            i.putExtra(Intent.EXTRA_SUBJECT, subject);
            i.putExtra(Intent.EXTRA_TEXT, text);
            startActivity(Intent.createChooser(i, subject));
        });
    }

    /** Shares files from the app's own storage through {@link FilesProvider}. */
    public void shareFiles(String[] paths, String mime, String subject) {
        runOnUiThread(() -> {
            ArrayList<Uri> uris = new ArrayList<>();
            for (String p : paths) uris.add(FilesProvider.uriFor(this, new File(p)));
            if (uris.isEmpty()) return;
            Intent i;
            if (uris.size() == 1) {
                i = new Intent(Intent.ACTION_SEND);
                i.putExtra(Intent.EXTRA_STREAM, uris.get(0));
                i.setClipData(ClipData.newRawUri(subject, uris.get(0)));
            } else {
                i = new Intent(Intent.ACTION_SEND_MULTIPLE);
                i.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris);
                ClipData clip = ClipData.newRawUri(subject, uris.get(0));
                for (int k = 1; k < uris.size(); k++) clip.addItem(new ClipData.Item(uris.get(k)));
                i.setClipData(clip);
            }
            i.setType(mime);
            i.putExtra(Intent.EXTRA_SUBJECT, subject);
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivity(Intent.createChooser(i, subject));
        });
    }

    public void copyText(String label, String text) {
        runOnUiThread(() -> {
            ClipboardManager cm = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            if (cm != null) cm.setPrimaryClip(ClipData.newPlainText(label, text));
        });
    }

    public void setLandscape(boolean on) {
        runOnUiThread(() -> setRequestedOrientation(on
                ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED));
    }

    public void openUrl(String url) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
            } catch (Exception ignored) {
            }
        });
    }

    // --- Activity results ---

    /** Returns false when the phone has no speech recogniser. */
    public boolean startSpeech(int request, String prompt) {
        Intent i = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH);
        i.putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM);
        i.putExtra(RecognizerIntent.EXTRA_PROMPT, prompt);
        if (i.resolveActivity(getPackageManager()) == null) return false;
        pendingSpeech = request;
        runOnUiThread(() -> {
            try {
                startActivityForResult(i, REQ_SPEECH);
            } catch (Exception e) {
                deliver(pendingSpeech, 0, e.getMessage(), null, null);
            }
        });
        return true;
    }

    /** Opens the system file picker for the given MIME types. */
    public void pickFile(int request, String[] mimes) {
        pendingFile = request;
        runOnUiThread(() -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            i.setType(mimes.length == 1 ? mimes[0] : "*/*");
            if (mimes.length > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, mimes);
            try {
                startActivityForResult(i, REQ_FILE);
            } catch (Exception e) {
                deliver(pendingFile, 0, e.getMessage(), null, null);
            }
        });
    }

    /** Full-resolution photo through the camera app, written to our own file. */
    public void takePhoto(int request) {
        pendingCamera = request;
        runOnUiThread(() -> {
            try {
                File dir = new File(getFilesDir(), "cache/camera");
                dir.mkdirs();
                cameraFile = new File(dir, "capture.jpg");
                Uri out = FilesProvider.uriFor(this, cameraFile);
                Intent i = new Intent(MediaStore.ACTION_IMAGE_CAPTURE);
                i.putExtra(MediaStore.EXTRA_OUTPUT, out);
                i.setClipData(ClipData.newRawUri("photo", out));
                i.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivityForResult(i, REQ_CAMERA);
            } catch (Exception e) {
                deliver(pendingCamera, 0, e.getMessage(), null, null);
            }
        });
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        boolean ok = result == RESULT_OK;
        try {
            if (code == REQ_SPEECH) {
                ArrayList<String> r = ok && data != null ? data.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS) : null;
                String text = r != null && !r.isEmpty() ? r.get(0) : null;
                deliver(pendingSpeech, text != null ? 1 : 0, text, null, null);
            } else if (code == REQ_FILE) {
                Uri uri = ok && data != null ? data.getData() : null;
                if (uri == null) {
                    deliver(pendingFile, 0, null, null, null);
                } else {
                    deliver(pendingFile, 2, displayName(uri), getContentResolver().getType(uri), readAll(getContentResolver().openInputStream(uri)));
                }
            } else if (code == REQ_CAMERA) {
                if (ok && cameraFile != null && cameraFile.length() > 0) {
                    byte[] b = readAll(new java.io.FileInputStream(cameraFile));
                    cameraFile.delete();
                    deliver(pendingCamera, 2, "camera.jpg", "image/jpeg", b);
                } else {
                    deliver(pendingCamera, 0, null, null, null);
                }
            }
        } catch (Throwable t) {
            int req = code == REQ_SPEECH ? pendingSpeech : code == REQ_FILE ? pendingFile : pendingCamera;
            deliver(req, 0, t.getMessage(), null, null);
        }
    }

    private static void deliver(int request, int kind, String text, String mime, byte[] data) {
        try {
            onResult(request, kind, text, mime, data);
        } catch (UnsatisfiedLinkError ignored) {
        }
    }

    private String displayName(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) return c.getString(0);
        } catch (Exception ignored) {
        }
        String p = uri.getLastPathSegment();
        return p != null ? p : "file";
    }

    private static byte[] readAll(InputStream in) throws java.io.IOException {
        try (InputStream s = in) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[65536];
            int n;
            while ((n = s.read(buf)) > 0) out.write(buf, 0, n);
            return out.toByteArray();
        }
    }

    // --- API keys, encrypted with a key kept in the Android Keystore ---

    private static final String KEY_ALIAS = "aerofast_api_keys";

    private static SecretKey keystoreKey() throws Exception {
        KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
        ks.load(null);
        if (ks.containsAlias(KEY_ALIAS)) return ((KeyStore.SecretKeyEntry) ks.getEntry(KEY_ALIAS, null)).getSecretKey();
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build());
        return g.generateKey();
    }

    /** "iv:ciphertext" in Base64, or "ERR:" and the reason if the Keystore refuses. */
    public String encrypt(String plain) {
        try {
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.ENCRYPT_MODE, keystoreKey());
            byte[] ct = c.doFinal(plain.getBytes(StandardCharsets.UTF_8));
            return Base64.encodeToString(c.getIV(), Base64.NO_WRAP) + ":" + Base64.encodeToString(ct, Base64.NO_WRAP);
        } catch (Exception e) {
            return "ERR:" + e;
        }
    }

    /** The plain text, or "" if it cannot be decrypted (for example after a restore to another phone). */
    public String decrypt(String stored) {
        try {
            String[] p = stored.split(":", 2);
            if (p.length != 2) return "";
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.DECRYPT_MODE, keystoreKey(), new GCMParameterSpec(128, Base64.decode(p[0], Base64.NO_WRAP)));
            return new String(c.doFinal(Base64.decode(p[1], Base64.NO_WRAP)), StandardCharsets.UTF_8);
        } catch (Exception e) {
            return "";
        }
    }

    // --- PDF pages (Android's PdfRenderer) ---

    /** Pages in the PDF at path, or 0 if it cannot be opened. */
    public int pdfPageCount(String path) {
        try (android.os.ParcelFileDescriptor pfd = android.os.ParcelFileDescriptor.open(new File(path), android.os.ParcelFileDescriptor.MODE_READ_ONLY);
             android.graphics.pdf.PdfRenderer r = new android.graphics.pdf.PdfRenderer(pfd)) {
            return r.getPageCount();
        } catch (Exception e) {
            return 0;
        }
    }

    /** One page as PNG, about 1600 px on its long side (scale 1.5 – 3), on white; null on failure. */
    public byte[] pdfPagePng(String path, int index) {
        try (android.os.ParcelFileDescriptor pfd = android.os.ParcelFileDescriptor.open(new File(path), android.os.ParcelFileDescriptor.MODE_READ_ONLY);
             android.graphics.pdf.PdfRenderer r = new android.graphics.pdf.PdfRenderer(pfd)) {
            int n = r.getPageCount();
            if (n <= 0) return null;
            try (android.graphics.pdf.PdfRenderer.Page page = r.openPage(Math.max(0, Math.min(index, n - 1)))) {
                float scale = Math.max(1.5f, Math.min(3.0f, 1600f / Math.max(page.getWidth(), page.getHeight())));
                int w = Math.max(1, (int) (page.getWidth() * scale)), h = Math.max(1, (int) (page.getHeight() * scale));
                android.graphics.Bitmap bmp = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888);
                new android.graphics.Canvas(bmp).drawColor(android.graphics.Color.WHITE);
                page.render(bmp, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out);
                bmp.recycle();
                return out.toByteArray();
            }
        } catch (Exception e) {
            return null;
        }
    }

    // --- On-phone OCR (ML Kit) ---

    /** Text lines read from a PNG/JPEG image; blocks, so Rust calls it from a worker thread. */
    public String[] ocrLines(byte[] image) throws Exception {
        android.graphics.Bitmap bmp = android.graphics.BitmapFactory.decodeByteArray(image, 0, image.length);
        if (bmp == null) throw new IllegalArgumentException("unreadable image");
        com.google.mlkit.vision.text.Text text = com.google.android.gms.tasks.Tasks.await(
                com.google.mlkit.vision.text.TextRecognition.getClient(com.google.mlkit.vision.text.latin.TextRecognizerOptions.DEFAULT_OPTIONS)
                        .process(com.google.mlkit.vision.common.InputImage.fromBitmap(bmp, 0)));
        ArrayList<String> out = new ArrayList<>();
        for (com.google.mlkit.vision.text.Text.TextBlock b : text.getTextBlocks())
            for (com.google.mlkit.vision.text.Text.Line l : b.getLines()) out.add(l.getText());
        return out.toArray(new String[0]);
    }

    // --- MP4 ---

    public Mp4Writer newMp4Writer(String path, int width, int height, int fps, int bitRate) throws java.io.IOException {
        return new Mp4Writer(path, width, height, fps, bitRate);
    }
}
