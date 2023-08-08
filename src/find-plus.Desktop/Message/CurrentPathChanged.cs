using CommunityToolkit.Mvvm.Messaging.Messages;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.Message
{
	public class CurrentPathChanged : ValueChangedMessage<string>
	{
		public CurrentPathChanged(string value) : base(value)
		{
		}
	}
}
