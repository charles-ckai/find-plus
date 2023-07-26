using Avalonia.Controls;
using Avalonia.Platform;
using find_plus.Controls;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Controls;
using System.Windows.Forms.Integration;

namespace find_plus
{
    public class WpfEmbed : NativeControlHost
    {
        private System.Windows.Controls.UserControl wpfUserControl;
        public WpfEmbed(System.Windows.Controls.UserControl userControl)
        {
            wpfUserControl = userControl;
        }
        protected override IPlatformHandle CreateNativeControlCore(IPlatformHandle parent)
        {
            if (RuntimeInformation.IsOSPlatform(OSPlatform.Windows))
            {

                // use ElementHost to produce a win32 Handle for embedding
                ElementHost elementHost = new ElementHost();

                elementHost.Child = wpfUserControl;

                return new PlatformHandle(elementHost.Handle, "Hndl");
            }
            return base.CreateNativeControlCore(parent);
        }

        protected override void DestroyNativeControlCore(IPlatformHandle control)
        {
            if (RuntimeInformation.IsOSPlatform(OSPlatform.Windows))
            {
                // destroy the win32 window
                WinApi.DestroyWindow(control.Handle);

                return;
            }

            base.DestroyNativeControlCore(control);
        }
    }
}
