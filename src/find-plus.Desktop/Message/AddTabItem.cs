using CommunityToolkit.Mvvm.Messaging.Messages;
using find_plus.Common.Models;

namespace find_plus.Desktop.Message
{
	public class AddTabItem : ValueChangedMessage<FileTreeItem>
	{
		public AddTabItem(FileTreeItem value) : base(value)
		{
		}
	}
}
