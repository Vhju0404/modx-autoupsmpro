using Mod.Core;
using Mod.UpSmPro;
using ModKit;

namespace Mod
{
    /// <summary>
    /// Điểm đăng ký tập trung các plugin chạy trên NroClient250 — Auto Up SM & Vàng Pro.
    /// </summary>
    public static class ModRegistry
    {
        public static void RegisterAll()
        {
            ModHost.Register(SessionGuard.Instance);
            ModHost.Register(MapRouter.Instance);
            ModHost.Register(CaptchaSender.Instance);
#if DEBUG
            ModHost.Register(DevPilot.Instance);
#endif
            ModHost.Register(UpSmProPlugin.Instance);
        }

        public static void RegisterSelfTests()
        {
            ModSelfTest.ExtraPluginTests = UpSmProSelfTest.Run;
        }
    }
}
