using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common.Extention;
using find_plus.Common.Models;
using find_plus.Desktop.Message;
using Syncfusion.Linq;
using System.Collections.ObjectModel;
using System.IO;

namespace find_plus.Desktop.ViewModels
{
	public partial class FileTreeViewModel : ObservableObject, IRecipient<CurrentPathChanged>
	{
		private ObservableCollection<FileTreeItem> items;

		public ObservableCollection<FileTreeItem> Items
		{
			get => items;
			set => SetProperty(ref items, value);
		}
        public FileTreeViewModel()
        {
			WeakReferenceMessenger.Default.Register<CurrentPathChanged>(this);

		}
		[ObservableProperty]
		private string currentPath;

		public void Receive(CurrentPathChanged message)
		{
			CurrentPath = message.Value;
			Items = FileTreeExtension.GetSubfolders(message.Value);
		}
	
	}
}
