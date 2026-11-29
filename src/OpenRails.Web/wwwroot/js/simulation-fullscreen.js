export async function toggle(selector) {
    const target = document.querySelector(selector);
    if (!target) throw new Error("Open Rails game surface was not found.");
    if (document.fullscreenElement) {
        await document.exitFullscreen();
        return false;
    }
    if (typeof target.requestFullscreen !== "function")
        throw new Error("This browser does not support fullscreen mode.");
    await target.requestFullscreen();
    return true;
}
