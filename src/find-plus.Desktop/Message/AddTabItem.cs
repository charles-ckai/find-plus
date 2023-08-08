using CommunityToolkit.Mvvm.Messaging.Messages;
using find_plus.Desktop.Models;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.Message
{
	public class AddTabItem : ValueChangedMessage<FileTreeItem>
	{
		public AddTabItem(FileTreeItem value) : base(value)
		{
		}
	}
}
