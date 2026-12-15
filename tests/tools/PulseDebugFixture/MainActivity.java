package org.pulse.fixture;

import android.app.Activity;
import android.os.Bundle;
import android.widget.Button;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;

public final class MainActivity extends Activity {
    private int count;
    private int displayed;
    private Button view;

    private int checkpoint(int previous) {
        return previous + 1;
    }

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        view = new Button(this);
        setContentView(view);
        view.setText("Pulse debug fixture");
        // A new process must never replay an earlier desktop request.
        for (String name : new String[]{"request", "snapshot", "gate", "step", "reply"}) {
            new File(getFilesDir(), name).delete();
        }
        System.loadLibrary("pulsefixture");
        view.setOnClickListener(v -> {
            if (displayed == count) advance();
        });
        advance();
        view.postDelayed(this::pollGate, 80);
    }

    private void pollGate() {
        if (isFinishing() || isDestroyed()) return;
        try {
            if (displayed != count) checkReply();
            File gate = new File(getFilesDir(), "gate");
            if (displayed == count && gate.isFile()) {
                String line = new String(Files.readAllBytes(gate.toPath()));
                if (line.matches("[0-9]{1,32} " + count) && gate.delete()) advance();
            }
        } catch (IOException ignored) {
            // The runtime may be publishing a reply. Retry on the next tick.
        }
        view.postDelayed(this::pollGate, 80);
    }

    private void advance() {
        count = checkpoint(count);
        try {
            Files.write(new File(getFilesDir(), "step").toPath(), Integer.toString(count).getBytes());
        } catch (IOException e) {
            throw new AssertionError(e);
        }
    }

    private void checkReply() throws IOException {
        String reply = new String(Files.readAllBytes(new File(getFilesDir(), "reply").toPath()));
        if (reply.equals("Frida 17.9.5 | pid " + android.os.Process.myPid() + " | step " + count)) {
            displayed = count;
            android.util.Log.i("PulseFixture", reply);
            view.setText("Pulse debug fixture\n" + reply + "\nTap to advance");
        }
    }
}
