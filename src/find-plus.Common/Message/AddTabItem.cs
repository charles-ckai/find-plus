using CommunityToolkit.Mvvm.Messaging.Messages;
using find_plus.Common.Folder;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common
{
	public class AddTabItem : ValueChangedMessage<Node>
	{
		public AddTabItem(Node value) : base(value)
		{
		}
	}
}
