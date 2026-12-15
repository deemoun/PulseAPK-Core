// The fixture has two fixed messages. No script input or network listener.
const base = '/data/user/0/org.pulse.fixture/files/';
let seen = '';
let pending = null;
let previous = '';
setInterval(function () {
    try {
        const step = File.readAllText(base + 'step');
        if (!/^[0-9]{1,9}$/.test(step)) return;
        const state = 'Frida ' + Frida.version + ' | pid ' + Process.id + ' | step ' + step;
        if (step !== previous) {
            File.writeAllText(base + 'reply', state);
            previous = step;
        }
        if (pending !== null) {
            if (+step > pending.before) {
                File.writeAllText(base + 'snapshot', pending.id + ' ' + state);
                pending = null;
            } else if (Date.now() < pending.deadline) {
                return;
            } else {
                pending = null;
            }
        }
        const request = File.readAllText(base + 'request');
        const match = /^([0-9]{1,32}) (inspect|step)\n$/.exec(request);
        if (!match || match[1] === seen) return;
        seen = match[1];
        if (match[2] === 'step') {
            pending = { id: seen, before: +step, deadline: Date.now() + 1500 };
            File.writeAllText(base + 'gate', seen + ' ' + step);
        } else {
            File.writeAllText(base + 'snapshot', seen + ' ' + state);
        }
    } catch (_) {
        // An incomplete read during an update is retried on the next tick.
    }
}, 50);
