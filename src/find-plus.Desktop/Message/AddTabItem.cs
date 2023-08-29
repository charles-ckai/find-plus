using CommunityToolkit.Mvvm.Messaging.Messages;
using find_plus.Common.Models;
using find_plus.Common.Search;
using System.Collections.Generic;
using System.Windows.Documents;

namespace find_plus.Desktop.Message
{
	public class AddTabItem : ValueChangedMessage<FileTreeItem>
	{
		public AddTabItem(FileTreeItem value) : base(value)
		{
		}
        public List<SearchMatchBase> SearchMatchs { get; set; }

        public SearchMatchBase CurrentMatch { get; set; }
    }
}
