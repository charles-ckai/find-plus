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
    public class Embed : NativeControlHost
    {
        
        public Embed(INativeDemoControl nativeDemoControl)
        {
            Implementation = nativeDemoControl;
        }
        public INativeDemoControl? Implementation { get; set; }

       
        protected override IPlatformHandle CreateNativeControlCore(IPlatformHandle parent)
        {
            return Implementation?.CreateControl(parent, () => base.CreateNativeControlCore(parent))
               ?? base.CreateNativeControlCore(parent);
        }

        protected override void DestroyNativeControlCore(IPlatformHandle control)
        {

            base.DestroyNativeControlCore(control);
        }
    }
    public interface INativeDemoControl
    {
        /// <param name="isSecond">Used to specify which control should be displayed as a demo</param>
        /// <param name="parent"></param>
        /// <param name="createDefault"></param>
        IPlatformHandle CreateControl(IPlatformHandle parent, Func<IPlatformHandle> createDefault);
    }
}
