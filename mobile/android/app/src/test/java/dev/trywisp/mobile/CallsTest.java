package dev.trywisp.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeSet;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;
import org.junit.Test;

/** Everything the app (apps/native, in Rust) asks of its phone is something Android and the iPhone answer. */
public class CallsTest {
    private static final Path ROOT = Path.of("../../..");
    private static final Pattern CALL = Pattern.compile("(?:\\.phone|native::(?:ask|tell)|\\bask_within|\\btell|\\bask)\\(\\s*\"([a-z][A-Za-z]+)\"");
    /** Pushed notes come through Apple; Android keeps its own line open (TunnelService), and has SSH on from the start. */
    private static final List<String> IPHONE_ONLY = List.of("pushToken", "setSshEnabled");
    /** The Rust tests' own. */
    private static final List<String> MADE_UP = List.of("echo", "late");

    @Test
    public void everyCallIsAnswered() throws IOException {
        TreeSet<String> asked = new TreeSet<>();
        try (Stream<Path> all = Files.walk(ROOT.resolve("apps/native/src"))) {
            for (Path p : (Iterable<Path>) all.filter(x -> x.toString().endsWith(".rs"))::iterator) {
                Matcher m = CALL.matcher(read(p));
                while (m.find()) asked.add(m.group(1));
            }
        }
        asked.removeAll(MADE_UP);
        assertTrue("found them in the source: " + asked, asked.size() > 15);

        TreeSet<String> here = new TreeSet<>(IPHONE_ONLY);
        for (Class<?> c : List.of(WispSshPlugin.class, Notifications.class, Capture.class)) {
            for (var m : c.getMethods()) if (m.isAnnotationPresent(PhoneMethod.class)) here.add(m.getName());
        }
        assertEquals("not answered on Android", List.of(), without(asked, here));

        StringBuilder swift = new StringBuilder();
        try (Stream<Path> all = Files.list(ROOT.resolve("mobile/ios/App/App"))) {
            for (Path p : (Iterable<Path>) all.filter(x -> x.toString().endsWith(".swift"))::iterator) swift.append(read(p));
        }
        TreeSet<String> there = new TreeSet<>();
        for (String name : asked) if (swift.indexOf("\"" + name + "\"") >= 0) there.add(name);
        assertEquals("not answered on the iPhone", List.of(), without(asked, there));
    }

    private static String read(Path p) throws IOException {
        return new String(Files.readAllBytes(p), StandardCharsets.UTF_8);
    }

    private static List<String> without(TreeSet<String> all, TreeSet<String> some) {
        List<String> left = new ArrayList<>(all);
        left.removeAll(some);
        return left;
    }
}
