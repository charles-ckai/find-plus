using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Pages
{
    public partial class TabView : IRecipient<AddTabItem>
    {
        public TabView()
        {
            WeakReferenceMessenger.Default.Register(this);
        }
      
    }
}
