using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels.Contents
{
	public partial class ContentBaseViewModel : ObservableRecipient
	{
		[ObservableProperty]
		public bool isLoading;
    }
}
