using CommunityToolkit.Mvvm.Messaging.Messages;
using find_plus.Common.Models;
using find_plus.Common.Search;

namespace find_plus.Desktop.Message
{
	public class AddTabItem : ValueChangedMessage<FileTreeItem>
	{
		public AddTabItem(FileTreeItem value) : base(value)
		{
		}
		
		public int LineNumber { get; set; }

		public int PageNumber { get; set; }

    }
}
