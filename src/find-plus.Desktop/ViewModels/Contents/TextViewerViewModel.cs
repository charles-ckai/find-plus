using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Common.Models;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels.Contents
{
	public partial class TextViewerViewModel : ObservableRecipient
	{
		public TextViewerViewModel(TextViewInfo textViewInfo)
		{
			documentRoot = new DocumentRootViewModel();
			documentRoot.LoadDocument(textViewInfo.Path);

		}
		[ObservableProperty]
		private DocumentRootViewModel documentRoot;
	}
}
