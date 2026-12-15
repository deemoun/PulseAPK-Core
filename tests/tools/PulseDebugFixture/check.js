const base = '/data/user/0/org.pulse.fixture/files/';
let previous='';
setInterval(function () {
    try {
        const step=File.readAllText(base+'step');
        if (step!==previous && /^[0-9]+$/.test(step)) {
            File.writeAllText(base+'reply','Frida '+Frida.version+' | pid '+Process.id+' | step '+step);
            previous=step;
        }
    } catch (_) {}
},50);
