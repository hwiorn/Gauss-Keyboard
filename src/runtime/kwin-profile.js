// Optional Plasma 6 script. Load explicitly only with GAUSS_KWIN_PROFILE=1.
// Only a desktop entry ID is sent, and only while a non-sensitive target exists.
const endpoint = "org.gauss.Keyboard.Profile";
function reportGaussProfile() {
    callDBus(endpoint, "/Profile", endpoint, "Ticket", function (ticket) {
        if (typeof ticket !== "string" || !ticket) return;
        const active = workspace.activeWindow;
        const id = active && active.desktopFileName || "";
        callDBus(endpoint, "/Profile", endpoint, "Publish", ticket,
                 /^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,127}$/.test(id) ? id : "");
    });
}
workspace.windowActivated.connect(reportGaussProfile);
const refreshGaussProfile = new QTimer();
refreshGaussProfile.interval = 750;
refreshGaussProfile.timeout.connect(reportGaussProfile);
refreshGaussProfile.start();
