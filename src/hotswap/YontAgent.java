import java.lang.instrument.ClassDefinition;
import java.lang.instrument.Instrumentation;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Çalışan programın içinde bekler; yont'un derlediği sınıfları eskileriyle değiştirir. */
public class YontAgent implements Runnable {
    /** JVM'in sınıf değiştirme arayüzü. */
    private static Instrumentation inst;
    /** İsteklerin geldiği klasör. */
    private static Path dir;

    /** Program açılırken JVM çağırır; `args` klasörün yoludur. */
    public static void premain(String args, Instrumentation i) {
        inst = i;
        dir = Paths.get(args);
        Thread t = new Thread(new YontAgent(), "yont");
        t.setDaemon(true);
        t.start();
    }

    /** Hazır olduğunu yazar, sonra istek bekler. */
    @Override
    public void run() {
        try {
            put("ready", System.getProperty("java.home"));
            while (true) {
                Thread.sleep(200);
                Path go = dir.resolve("go");
                if (Files.exists(go)) {
                    List<String> lines = Files.readAllLines(go, StandardCharsets.UTF_8);
                    Files.delete(go);
                    put("out-" + lines.get(0), swap(lines.subList(1, lines.size())));
                }
            }
        } catch (Exception e) {
            // Klasör silinmişse yont kapanmıştır; program etkilenmeden sürer.
        }
    }

    /** `ad<sekme>dosya` satırlarındaki sınıfları değiştirir. */
    private static String swap(List<String> lines) {
        try {
            Map<String, byte[]> code = new HashMap<>();
            for (String l : lines) {
                String[] p = l.split("\t", 2);
                code.put(p[0], Files.readAllBytes(Paths.get(p[1])));
            }
            List<ClassDefinition> all = new ArrayList<>();
            for (Class<?> c : inst.getAllLoadedClasses()) {
                byte[] b = code.get(c.getName());
                if (b != null && inst.isModifiableClass(c)) {
                    all.add(new ClassDefinition(c, b));
                }
            }
            if (!all.isEmpty()) {
                inst.redefineClasses(all.toArray(new ClassDefinition[0]));
            }
            return "ok " + all.size();
        } catch (Throwable t) {
            return "err " + t.getClass().getSimpleName() + ": " + t.getMessage();
        }
    }

    /** Dosyayı yarım görünmeyecek biçimde yazar. */
    private static void put(String name, String text) throws Exception {
        Path tmp = dir.resolve(name + ".tmp");
        Files.write(tmp, text.getBytes(StandardCharsets.UTF_8));
        Files.move(tmp, dir.resolve(name), StandardCopyOption.ATOMIC_MOVE);
    }
}
