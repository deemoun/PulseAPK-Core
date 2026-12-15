package org.pulse.fixture;
import android.app.Activity;
import android.os.Bundle;
import android.widget.Button;
import java.io.File;
import java.nio.file.Files;
public final class MainActivity extends Activity {
    private int count;
    private Button view;
    private int checkpoint(int previous) {return previous + 1;}
    public void onCreate(Bundle state) {
        super.onCreate(state);
        view=new Button(this);
        setContentView(view);
        view.setText("Pulse debug fixture");
        System.loadLibrary("pulsefixture");
        view.setOnClickListener(v -> advance());
        advance();
    }
    private void advance() {
        count=checkpoint(count);
        try {
            Files.write(new File(getFilesDir(),"step").toPath(),Integer.toString(count).getBytes());
        } catch(Exception e) {throw new AssertionError(e);}
        view.postDelayed(this::checkReply,300);
    }
    private void checkReply() {
        try {
            String reply=new String(Files.readAllBytes(new File(getFilesDir(),"reply").toPath()));
            if(reply.equals("Frida 17.9.5 | pid "+android.os.Process.myPid()+" | step "+count)){
                android.util.Log.i("PulseFixture",reply);
                view.setText("Pulse debug fixture\n"+reply+"\nTap to advance");
            }
        } catch(Exception e) {android.util.Log.e("PulseFixture","No reply",e);}
    }
}
