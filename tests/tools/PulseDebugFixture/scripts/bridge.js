// The activity displays this file after receiving its normal checkpoint reply.
const PulseFixture = (() => {
    let handler = () => "Pulse debug fixture";
    return Object.freeze({
        onStep(fn) {
            if (typeof fn !== "function") throw new TypeError("Expected a callback");
            handler = fn;
        },
        render(step) {
            let text;
            try {
                text = String(handler({ step: Number(step), pid: Process.id })).slice(0, 160);
            } catch (e) {
                text = "Script error: " + String(e).slice(0, 120);
            }
            File.writeAllText("/data/user/0/org.pulse.fixture/files/pulse-title", text + "\n");
        }
    });
})();
