using find_plus.Common;
using Syncfusion.SfSkinManager;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Controls
{
   public class Manager:Singleton<Manager>
    {

        public void Init()
        {
            Syncfusion.Licensing.SyncfusionLicenseProvider.RegisterLicense("MjYwMjcyOEAzMjMyMmUzMDJlMzBTcXVqaE15UStnLzdyNHVOQnk1RFkzRFZuMHJtaU1vM0JFTytxazc5dStNPQ==");
            SfSkinManager.ApplyStylesOnApplication = true;

        }
    }
}
