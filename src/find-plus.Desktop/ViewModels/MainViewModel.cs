using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Desktop.Message;
using Microsoft.VisualBasic.ApplicationServices;
using Syncfusion.Windows.Shared;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels
{
	public partial class MainViewModel : ObservableObject
	{
		[ObservableProperty]
		private string? currentDirPath;
		partial void OnCurrentDirPathChanged(string? value)
		{
			if (!string.IsNullOrWhiteSpace(currentDirPath))
				WeakReferenceMessenger.Default.Send(new CurrentPathChanged(currentDirPath));
		}
		
	}
}
